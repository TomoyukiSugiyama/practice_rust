use std::collections::HashMap;

use chrono::{DateTime, Utc};

use crate::{
    indicator,
    position::{ExitReason, PositionSide, PositionState, TradeRecord},
    signal::{SignalSide, TradeSignal},
    stock,
};

pub struct StrategyConfig {
    pub exit_threshold: f64,
    pub stop_loss_pct: f64,
    pub fee_rate: f64,
    pub slippage_rate: f64,
}

impl StrategyConfig {
    fn exec_buy_plice(&self, raw_price: f64) -> f64 {
        raw_price * (1.0 + self.slippage_rate)
    }

    fn exec_sell_plice(&self, raw_price: f64) -> f64 {
        raw_price * (1.0 - self.slippage_rate)
    }

    fn calc_round_trip_fee(&self, entry_exec: f64, exit_exec: f64) -> f64 {
        (entry_exec + exit_exec) * self.fee_rate
    }
}

pub fn run_strategy(
    bars: &[stock::Bar],
    momentum: &[indicator::SpreadMomentum],
    signals: &[TradeSignal],
    config: &StrategyConfig,
) -> Vec<TradeRecord> {
    let signal_map: HashMap<DateTime<Utc>, &SignalSide> =
        signals.iter().map(|s| (s.timestamp, &s.side)).collect();

    let mut state = PositionState::Flat;
    let mut trades = Vec::new();
    let mut bar_iter = bars.iter().peekable();

    let mut cooldown_bars: usize = 0;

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
                        state = match side {
                            SignalSide::Buy => PositionState::Long {
                                entry_price: config.exec_buy_plice(bar.close),
                                entry_time: curr.timestamp,
                            },
                            SignalSide::Sell => PositionState::Short {
                                entry_price: config.exec_sell_plice(bar.close),
                                entry_time: curr.timestamp,
                            },
                        };
                    }
                }
            }

            PositionState::Long {
                entry_price,
                entry_time,
            } => {
                let is_stop_loss = bar.low <= entry_price * (1.0 - config.stop_loss_pct);
                let is_take_profit = curr.momentum > 0.06
                    && prev2.momentum > prev1.momentum
                    && prev1.momentum > curr.momentum;
                let is_reverse_signal =
                    matches!(signal_map.get(&curr.timestamp), Some(SignalSide::Sell));

                if is_stop_loss || is_take_profit || is_reverse_signal {
                    let (row_exit, exit_reason) = if is_stop_loss {
                        cooldown_bars = 6;
                        (
                            entry_price * (1.0 - config.stop_loss_pct),
                            ExitReason::StopLoss,
                        )
                    } else {
                        (bar.close, ExitReason::MomentumExit)
                    };

                    let exit_price = config.exec_sell_plice(row_exit);
                    let gross_pnl = exit_price - entry_price;
                    let fee = config.calc_round_trip_fee(entry_price, exit_price);
                    let net_pnl = gross_pnl - fee;

                    trades.push(TradeRecord {
                        side: PositionSide::Long,
                        entry_time,
                        entry_price,
                        exit_time: curr.timestamp,
                        exit_price,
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
            } => {
                let is_stop_loss = bar.high >= entry_price * (1.0 + config.stop_loss_pct);
                let is_take_profit = curr.momentum < -0.06
                    && prev2.momentum < prev1.momentum
                    && prev1.momentum < curr.momentum;
                let is_reverse_signal =
                    matches!(signal_map.get(&curr.timestamp), Some(SignalSide::Buy));

                if is_stop_loss || is_take_profit || is_reverse_signal {
                    let (row_exit, exit_reason) = if is_stop_loss {
                        cooldown_bars = 6;
                        (
                            entry_price * (1.0 + config.stop_loss_pct),
                            ExitReason::StopLoss,
                        )
                    } else {
                        (bar.close, ExitReason::MomentumExit)
                    };

                    let exit_price = config.exec_buy_plice(row_exit);
                    let gross_pnl = entry_price - exit_price;
                    let fee = config.calc_round_trip_fee(entry_price, exit_price);
                    let net_pnl = gross_pnl - fee;

                    trades.push(TradeRecord {
                        side: PositionSide::Short,
                        entry_time,
                        entry_price,
                        exit_time: curr.timestamp,
                        exit_price,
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
