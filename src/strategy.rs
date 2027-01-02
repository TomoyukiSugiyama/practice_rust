use std::collections::HashMap;

use chrono::{DateTime, Utc};

use crate::{
    config::{AccountConfig, StrategyParams},
    indicator,
    position::{ExitReason, PositionSide, PositionState, TradeRecord},
    signal::{SignalSide, TradeSignal},
    stock,
};

#[derive(Debug, Clone)]
pub enum StrategyAction {
    None,
    Enter {
        side: SignalSide,
        raw_price: f64,
    },
    Exit {
        pos_side: PositionSide,
        entry_price: f64,
        entry_time: DateTime<Utc>,
        size: f64,
        raw_exit_price: f64,
        reason: ExitReason,
    },
}

pub struct StrategyEngine {
    pub state: PositionState,
    pub cooldown_bars: usize,
}

impl StrategyEngine {
    pub fn new() -> Self {
        Self {
            state: PositionState::Flat,
            cooldown_bars: 0,
        }
    }

    pub fn evaluate_bar(
        &mut self,
        bar: &stock::Bar,
        prev2: &indicator::SpreadMomentum,
        prev1: &indicator::SpreadMomentum,
        curr: &indicator::SpreadMomentum,
        latest_signal: Option<&SignalSide>,
        params: &StrategyParams,
        allow_new_entry: bool,
    ) -> StrategyAction {
        if self.cooldown_bars > 0 {
            self.cooldown_bars -= 1;
        }

        match &self.state {
            PositionState::Flat => {
                if !allow_new_entry || self.cooldown_bars > 0 {
                    return StrategyAction::None;
                }
                if let Some(&side) = latest_signal {
                    return StrategyAction::Enter {
                        side,
                        raw_price: bar.close,
                    };
                }
                StrategyAction::None
            }

            PositionState::Long {
                entry_price,
                entry_time,
                size,
            } => {
                let entry_price = *entry_price;
                let entry_time = *entry_time;
                let size = *size;

                let sl_price = entry_price * (1.0 - params.stop_loss_pct);
                let is_stop_loss = bar.low <= sl_price;
                let is_take_profit = curr.momentum > params.take_profit_threshold
                    && prev2.momentum > prev1.momentum
                    && prev1.momentum > curr.momentum;
                let is_reverse_signal = matches!(latest_signal, Some(SignalSide::Sell));

                if is_stop_loss || is_take_profit || is_reverse_signal {
                    let (raw_exit_price, reason) = if is_stop_loss {
                        self.cooldown_bars = params.cooldown_bars;
                        (sl_price, ExitReason::StopLoss)
                    } else {
                        (bar.close, ExitReason::MomentumExit)
                    };

                    return StrategyAction::Exit {
                        pos_side: PositionSide::Long,
                        entry_price,
                        entry_time,
                        size,
                        raw_exit_price,
                        reason,
                    };
                }
                StrategyAction::None
            }

            PositionState::Short {
                entry_price,
                entry_time,
                size,
            } => {
                let entry_price = *entry_price;
                let entry_time = *entry_time;
                let size = *size;

                let sl_price = entry_price * (1.0 + params.stop_loss_pct);
                let is_stop_loss = bar.high >= sl_price;
                let is_take_profit = curr.momentum < -params.take_profit_threshold
                    && prev2.momentum < prev1.momentum
                    && prev1.momentum < curr.momentum;
                let is_reverse_signal = matches!(latest_signal, Some(SignalSide::Buy));

                if is_stop_loss || is_take_profit || is_reverse_signal {
                    let (raw_exit_price, reason) = if is_stop_loss {
                        self.cooldown_bars = params.cooldown_bars;
                        (sl_price, ExitReason::StopLoss)
                    } else {
                        (bar.close, ExitReason::MomentumExit)
                    };

                    return StrategyAction::Exit {
                        pos_side: PositionSide::Short,
                        entry_price,
                        entry_time,
                        size,
                        raw_exit_price,
                        reason,
                    };
                }
                StrategyAction::None
            }
        }
    }

    pub fn on_entered(
        &mut self,
        side: SignalSide,
        exec_price: f64,
        entry_time: DateTime<Utc>,
        size: f64,
    ) {
        if size <= 0.0 {
            self.state = PositionState::Flat;
            return;
        }
        self.state = match side {
            SignalSide::Buy => PositionState::Long {
                entry_price: exec_price,
                entry_time,
                size,
            },
            SignalSide::Sell => PositionState::Short {
                entry_price: exec_price,
                entry_time,
                size,
            },
        };
    }

    pub fn on_exited(&mut self) {
        self.state = PositionState::Flat;
    }
}

pub fn run_strategy(
    bars: &[stock::Bar],
    momentum: &[indicator::SpreadMomentum],
    signals: &[TradeSignal],
    params: &StrategyParams,
    account: &AccountConfig,
) -> Vec<TradeRecord> {
    let signal_map: HashMap<DateTime<Utc>, &SignalSide> =
        signals.iter().map(|s| (s.timestamp, &s.side)).collect();

    let mut engine = StrategyEngine::new();
    let mut trades = Vec::new();
    let mut bar_iter = bars.iter().peekable();
    let mut realized_pnl: f64 = 0.0;

    for win in momentum.windows(3) {
        let prev2 = &win[0];
        let prev1 = &win[1];
        let curr = &win[2];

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

        let latest_signal = signal_map.get(&curr.timestamp).copied();
        let action = engine.evaluate_bar(bar, prev2, prev1, curr, latest_signal, params, true);

        match action {
            StrategyAction::None => {}
            StrategyAction::Enter { side, raw_price } => {
                let current_equity = account.initial_capital + realized_pnl;
                let exec_price = match side {
                    SignalSide::Buy => params.exec_buy_plice(raw_price),
                    SignalSide::Sell => params.exec_sell_plice(raw_price),
                };
                let size = account.calc_lot_size(current_equity, exec_price, params.stop_loss_pct);
                engine.on_entered(side, exec_price, curr.timestamp, size);
            }
            StrategyAction::Exit {
                pos_side,
                entry_price,
                entry_time,
                size,
                raw_exit_price,
                reason,
            } => {
                let (exec_price, gross_pnl) = match pos_side {
                    PositionSide::Long => {
                        let p = params.exec_sell_plice(raw_exit_price);
                        (p, (p - entry_price) * size)
                    }
                    PositionSide::Short => {
                        let p = params.exec_buy_plice(raw_exit_price);
                        (p, (entry_price - p) * size)
                    }
                };
                let fee = params.calc_round_trip_fee(entry_price, exec_price) * size;
                let net_pnl = gross_pnl - fee;
                realized_pnl += net_pnl;

                trades.push(TradeRecord {
                    side: pos_side,
                    entry_time,
                    entry_price,
                    exit_time: curr.timestamp,
                    exit_price: exec_price,
                    size,
                    net_pnl,
                    gross_pnl,
                    cost: fee,
                    exit_reason: reason,
                });
                engine.on_exited();
            }
        }
    }

    trades
}
