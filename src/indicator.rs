use chrono::{DateTime, Utc};

use crate::stock;

pub struct IndicatorSeries {
    pub timestamp: DateTime<Utc>,
    pub data: f32,
}

pub fn ema(period: usize, data: &[stock::Bar]) -> Vec<IndicatorSeries> {
    let mut values: Vec<IndicatorSeries> = Vec::new();
    if period == 0 || data.len() < period {
        return values;
    }

    let mut ema = data.iter().take(period).map(|p| p.close).sum::<f32>() / period as f32;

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
