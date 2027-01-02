use chrono::{DateTime, Utc};

use crate::{config::StrategyParams, indicator, stock};

#[derive(Debug, Copy, Clone)]
pub enum SignalSide {
    Buy,
    Sell,
}

pub struct TradeSignal {
    pub timestamp: DateTime<Utc>,
    pub side: SignalSide,
}

pub fn detect_signals(
    bars: &[stock::Bar],
    momentum: &[indicator::SpreadMomentum],
    params: &StrategyParams,
) -> Vec<TradeSignal> {
    let mut signals = Vec::new();
    let mut bar_iter = bars.iter().peekable();

    // windows(2) とするとスパイクによりシグナルが点灯するため
    // 本数を増やしたことによりエントリーが遅れることがデメリット
    for win in momentum.windows(3) {
        let prev = &win[0];
        let mid = &win[1];
        let curr = &win[2];

        while let Some(b) = bar_iter.peek() {
            if b.timestamp < curr.timestamp {
                bar_iter.next();
            } else {
                break;
            }
        }

        let Some(bar) = bar_iter.peek() else {
            break;
        };
        if bar.timestamp != curr.timestamp {
            continue;
        }

        if curr.atr_pct < params.min_atr_pct {
            continue;
        }

        let is_bottom_turn = mid.momentum < -params.entry_threshold
            && mid.momentum >= -params.max_entry_threshold
            && mid.momentum <= prev.momentum
            && mid.momentum < curr.momentum
            && bar.close > bar.open;

        let is_top_turn = mid.momentum > params.entry_threshold
            && mid.momentum <= params.max_entry_threshold
            && mid.momentum >= prev.momentum
            && mid.momentum > curr.momentum
            && bar.close < bar.open;

        if is_bottom_turn {
            signals.push(TradeSignal {
                timestamp: curr.timestamp,
                side: SignalSide::Buy,
            });
        } else if is_top_turn {
            signals.push(TradeSignal {
                timestamp: curr.timestamp,
                side: SignalSide::Sell,
            });
        }
    }

    signals
}
