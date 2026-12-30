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

    for curr in momentum {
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
                if let Some(side) = signal_map.get(&curr.timestamp) {
                    state = match side {
                        SignalSide::Buy => PositionState::Long {
                            entry_price: bar.close,
                            entry_time: curr.timestamp,
                        },
                        SignalSide::Sell => PositionState::Short {
                            entry_price: bar.close,
                            entry_time: curr.timestamp,
                        },
                    };
                }
            }

            PositionState::Long {
                entry_price,
                entry_time,
            } => {
                let is_stop_loss = bar.low <= entry_price * (1.0 - config.stop_loss_pct);
                let is_momentum_exit = curr.momentum < config.exit_threshold;

                if is_stop_loss || is_momentum_exit {
                    let (exit_price, exit_reason) = if is_stop_loss {
                        (
                            entry_price * (1.0 - config.stop_loss_pct),
                            ExitReason::StopLoss,
                        )
                    } else {
                        (bar.close, ExitReason::MomentumExit)
                    };
                    trades.push(TradeRecord {
                        side: PositionSide::Long,
                        entry_time,
                        entry_price,
                        exit_time: curr.timestamp,
                        exit_price,
                        pnl: exit_price - entry_price,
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
                let is_momentum_exit = curr.momentum > -config.exit_threshold;

                if is_stop_loss || is_momentum_exit {
                    let (exit_price, exit_reason) = if is_stop_loss {
                        (
                            entry_price * (1.0 + config.stop_loss_pct),
                            ExitReason::StopLoss,
                        )
                    } else {
                        (bar.close, ExitReason::MomentumExit)
                    };
                    trades.push(TradeRecord {
                        side: PositionSide::Short,
                        entry_time,
                        entry_price,
                        exit_time: curr.timestamp,
                        exit_price,
                        pnl: entry_price - exit_price,
                        exit_reason,
                    });
                    state = PositionState::Flat;
                }
            }
        }
    }
    trades
}
