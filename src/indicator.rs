use chrono::{DateTime, Utc};

use crate::stock;

pub struct IndicatorSeries {
    pub timestamp: DateTime<Utc>,
    pub data: f32,
}

fn ema(period: usize, data: &[stock::Bar]) -> Vec<IndicatorSeries> {
    let mut values: Vec<IndicatorSeries> = Vec::new();
    if period == 0 || data.len() < period {
        return values;
    }

    let mut ema = data.iter().take(period).map(|p| p.close).sum::<f32>() / period as f32;
    values.push(IndicatorSeries {
        timestamp: data[period - 1].timestamp,
        data: ema,
    });

    let smoothing = 2.0 / (period as f32 + 1.0);
    for price in &data[period..] {
        ema = (price.close - ema) * smoothing + ema;
        values.push(IndicatorSeries {
            timestamp: price.timestamp,
            data: ema,
        });
    }
    values
}

// Indicator : delta ( EMA short - EMA long )
// Paramater : 短期EMA 10本 / 長期EMA 20本
pub fn ema_spread_momentum(data: &[stock::Bar]) -> Vec<IndicatorSeries> {
    let ema_short = ema(10, data);
    let ema_long = ema(20, data);

    let mut short_iter = ema_short.into_iter().peekable();
    let mut long_iter = ema_long.into_iter().peekable();
    let mut prev_spread: Option<f32> = None;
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

                let current_spread = s.data - l.data;

                if let Some(prev) = prev_spread {
                    result.push(IndicatorSeries {
                        timestamp: l.timestamp,
                        data: current_spread - prev,
                    });
                }

                prev_spread = Some(current_spread);
            }
        }
    }

    result
}
