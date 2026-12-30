use chrono::{DateTime, Utc};

use crate::{indicator, stock};

pub enum SignalSide {
    Buy,
    Sell,
}

pub struct TradeSignal {
    pub timestamp: DateTime<Utc>,
    pub side: SignalSide,
    pub price: f64,
}

pub fn detect_signals(
    bars: &[stock::Bar],
    momentum: &[indicator::IndicatorSeries],
    threshold: f64,
) -> Vec<TradeSignal> {
    let mut signals = Vec::new();
    let mut bar_iter = bars.iter().peekable();

    for win in momentum.windows(2) {
        let prev = &win[0];
        let curr = &win[1];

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

        let offset = bar.close * 0.005;

        if prev.data <= threshold && curr.data > threshold {
            signals.push(TradeSignal {
                timestamp: curr.timestamp,
                side: SignalSide::Buy,
                price: bar.low - offset,
            });
        } else if prev.data >= -threshold && curr.data < -threshold {
            signals.push(TradeSignal {
                timestamp: curr.timestamp,
                side: SignalSide::Sell,
                price: bar.high + offset,
            });
        }
    }

    signals
}
