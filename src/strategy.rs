use std::collections::HashMap;

use chrono::{DateTime, Utc};

use crate::{
    config::{AccountConfig, StrategyParams},
    indicator,
    position::{ExitReason, PositionSide, PositionState, TradeRecord},
    signal::{SignalSide, TradeSignal},
    stock,
};

pub fn run_strategy(
    bars: &[stock::Bar],
    momentum: &[indicator::SpreadMomentum],
    signals: &[TradeSignal],
    params: &StrategyParams,
    account: &AccountConfig,
) -> Vec<TradeRecord> {
    let signal_map: HashMap<DateTime<Utc>, &SignalSide> =
        signals.iter().map(|s| (s.timestamp, &s.side)).collect();

    let mut state = PositionState::Flat;
    let mut trades = Vec::new();
    let mut bar_iter = bars.iter().peekable();

    let mut cooldown_bars: usize = 0;

    let mut realized_pnl: f64 = 0.0;

    for win in momentum.windows(3) {
        let prev2 = &win[0];
        let prev1 = &win[1];
        let curr = &win[2];

        if cooldown_bars > 0 {
            cooldown_bars -= 1;
        }

        while let Some(b) = bar_iter.peek() {
            if b.timestamp < curr.timestamp {
                bar_iter.next();
            } else {
                break;
            }
        }
        let Some(bar) = bar_iter.peek() else { break };
        if bar.timestamp != curr.timestamp {
            continue;
        }

        match state {
            PositionState::Flat => {
                if cooldown_bars == 0 {
                    if let Some(side) = signal_map.get(&curr.timestamp) {
                        let current_equity = account.initial_capital + realized_pnl;
                        state = match side {
                            SignalSide::Buy => {
                                let entry_price = params.exec_buy_plice(bar.close);
                                let size = account.calc_lot_size(
                                    current_equity,
                                    entry_price,
                                    params.stop_loss_pct,
                                );
                                if size > 0.0 {
                                    PositionState::Long {
                                        entry_price,
                                        entry_time: curr.timestamp,
                                        size,
                                    }
                                } else {
                                    PositionState::Flat
                                }
                            }
                            SignalSide::Sell => {
                                let entry_price = params.exec_sell_plice(bar.close);
                                let size = account.calc_lot_size(
                                    current_equity,
                                    entry_price,
                                    params.stop_loss_pct,
                                );
                                if size > 0.0 {
                                    PositionState::Short {
                                        entry_price,
                                        entry_time: curr.timestamp,
                                        size,
                                    }
                                } else {
                                    PositionState::Flat
                                }
                            }
                        };
                    }
                }
            }

            PositionState::Long {
                entry_price,
                entry_time,
                size,
            } => {
                let is_stop_loss = bar.low <= entry_price * (1.0 - params.stop_loss_pct);
                // take_profit_threshold のみを条件にすると、ノイズに弱い
                let is_take_profit = curr.momentum > params.take_profit_threshold
                    && prev2.momentum > prev1.momentum
                    && prev1.momentum > curr.momentum;
                let is_reverse_signal =
                    matches!(signal_map.get(&curr.timestamp), Some(SignalSide::Sell));

                if is_stop_loss || is_take_profit || is_reverse_signal {
                    let (row_exit, exit_reason) = if is_stop_loss {
                        cooldown_bars = params.cooldown_bars;
                        (
                            entry_price * (1.0 - params.stop_loss_pct),
                            ExitReason::StopLoss,
                        )
                    } else {
                        (bar.close, ExitReason::MomentumExit)
                    };

                    let exit_price = params.exec_sell_plice(row_exit);
                    let gross_pnl = (exit_price - entry_price) * size;
                    let fee = params.calc_round_trip_fee(entry_price, exit_price) * size;
                    let net_pnl = gross_pnl - fee;

                    realized_pnl += net_pnl;

                    trades.push(TradeRecord {
                        side: PositionSide::Long,
                        entry_time,
                        entry_price,
                        exit_time: curr.timestamp,
                        exit_price,
                        size,
                        net_pnl,
                        gross_pnl,
                        cost: fee,
                        exit_reason,
                    });
                    state = PositionState::Flat;
                }
            }

            PositionState::Short {
                entry_price,
                entry_time,
                size,
            } => {
                let is_stop_loss = bar.high >= entry_price * (1.0 + params.stop_loss_pct);
                let is_take_profit = curr.momentum < -params.take_profit_threshold
                    && prev2.momentum < prev1.momentum
                    && prev1.momentum < curr.momentum;
                let is_reverse_signal =
                    matches!(signal_map.get(&curr.timestamp), Some(SignalSide::Buy));

                if is_stop_loss || is_take_profit || is_reverse_signal {
                    let (row_exit, exit_reason) = if is_stop_loss {
                        cooldown_bars = params.cooldown_bars;
                        (
                            entry_price * (1.0 + params.stop_loss_pct),
                            ExitReason::StopLoss,
                        )
                    } else {
                        (bar.close, ExitReason::MomentumExit)
                    };

                    let exit_price = params.exec_buy_plice(row_exit);
                    let gross_pnl = (entry_price - exit_price) * size;
                    let fee = params.calc_round_trip_fee(entry_price, exit_price) * size;
                    let net_pnl = gross_pnl - fee;

                    realized_pnl += net_pnl;

                    trades.push(TradeRecord {
                        side: PositionSide::Short,
                        entry_time,
                        entry_price,
                        exit_time: curr.timestamp,
                        exit_price,
                        size,
                        net_pnl,
                        gross_pnl,
                        cost: fee,
                        exit_reason,
                    });
                    state = PositionState::Flat;
                }
            }
        }
    }
    trades
}
