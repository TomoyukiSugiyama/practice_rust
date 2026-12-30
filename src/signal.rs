use chrono::{DateTime, Utc};

use crate::{indicator, stock};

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
    threshold: f64,
) -> Vec<TradeSignal> {
    let mut signals = Vec::new();
    let mut bar_iter = bars.iter().peekable();

    // windows(2) とするとスパイクによりシグナルが点灯するため
    // 本数を増やしたことによりエントリーが遅れることがデメリット
    for win in momentum.windows(3) {
        let prev1 = &win[0];
        let prev2 = &win[1];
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

        if curr.spread > 0.0
            && prev2.momentum <= threshold
            && prev1.momentum > threshold
            && curr.momentum > threshold
        {
            signals.push(TradeSignal {
                timestamp: curr.timestamp,
                side: SignalSide::Buy,
            });
        } else if curr.spread < 0.0
            && prev2.momentum >= -threshold
            && prev1.momentum < -threshold
            && curr.momentum < -threshold
        {
            signals.push(TradeSignal {
                timestamp: curr.timestamp,
                side: SignalSide::Sell,
            });
        }
    }

    signals
}
