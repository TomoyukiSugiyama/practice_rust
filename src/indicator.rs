use chrono::{DateTime, Utc};

use crate::stock;

pub struct IndicatorSeries {
    pub timestamp: DateTime<Utc>,
    pub data: f64,
}

fn ema(period: usize, data: &[stock::Bar]) -> Vec<IndicatorSeries> {
    let mut values: Vec<IndicatorSeries> = Vec::new();
    if period == 0 || data.len() < period {
        return values;
    }

    let mut ema = data.iter().take(period).map(|p| p.close).sum::<f64>() / period as f64;
    values.push(IndicatorSeries {
        timestamp: data[period - 1].timestamp,
        data: ema,
    });

    let smoothing = 2.0 / (period as f64 + 1.0);
    for price in &data[period..] {
        ema = (price.close - ema) * smoothing + ema;
        values.push(IndicatorSeries {
            timestamp: price.timestamp,
            data: ema,
        });
    }
    values
}

pub struct SpreadMomentum {
    pub timestamp: DateTime<Utc>,
    pub spread: f64,
    pub momentum: f64,
}

// Indicator : delta ( EMA short - EMA long )
// Paramater : 短期EMA 8本 / 長期EMA 21本
pub fn ema_spread_momentum(data: &[stock::Bar]) -> Vec<SpreadMomentum> {
    let ema_short = ema(8, data);
    let ema_long = ema(21, data);

    let mut short_iter = ema_short.into_iter().peekable();
    let mut long_iter = ema_long.into_iter().peekable();
    let mut prev_spread: Option<f64> = None;
    let mut result = Vec::new();

    while let (Some(s), Some(l)) = (short_iter.peek(), long_iter.peek()) {
        match s.timestamp.cmp(&l.timestamp) {
            std::cmp::Ordering::Less => {
                short_iter.next();
            }
            std::cmp::Ordering::Greater => {
                long_iter.next();
            }
            std::cmp::Ordering::Equal => {
                let s = short_iter.next().unwrap();
                let l = long_iter.next().unwrap();

                let current_spread = if l.data != 0.0 {
                    (s.data - l.data) / l.data
                } else {
                    0.0
                };

                if let Some(prev) = prev_spread {
                    result.push(SpreadMomentum {
                        timestamp: l.timestamp,
                        spread: current_spread,
                        momentum: current_spread - prev,
                    });
                }

                prev_spread = Some(current_spread);
            }
        }
    }

    result
}
