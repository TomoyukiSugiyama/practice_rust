use std::collections::HashMap;

use chrono::{DateTime, Utc};

use crate::{config::StrategyParams, stock};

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
    pub ema_short: f64,
    pub ema_long: f64,
    pub spread: f64,
    pub momentum: f64,
}

// Indicator : delta ( EMA short - EMA long )
// Paramater : 短期EMA 8本 / 長期EMA 21本
pub fn ema_spread_momentum(data: &[stock::Bar], params: &StrategyParams) -> Vec<SpreadMomentum> {
    let ema_short = ema(params.ema_short_period, data);
    let ema_long = ema(params.ema_long_period, data);
    let atr_series = atr(params.atr_period, data);

    let atr_map: HashMap<DateTime<Utc>, f64> = atr_series
        .into_iter()
        .map(|a| (a.timestamp, a.data))
        .collect();
    let close_map: HashMap<DateTime<Utc>, f64> =
        data.iter().map(|b| (b.timestamp, b.close)).collect();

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
                    let raw_momentum_pct = current_spread - prev;

                    if let (Some(&atr_val), Some(&close_val)) =
                        (atr_map.get(&l.timestamp), close_map.get(&l.timestamp))
                    {
                        let atr_pct = if close_val > 0.0 {
                            atr_val / close_val
                        } else {
                            0.0
                        };

                        let norm_momentum = if atr_pct > 0.0 {
                            raw_momentum_pct / atr_pct
                        } else {
                            0.0
                        };

                        result.push(SpreadMomentum {
                            timestamp: l.timestamp,
                            ema_short: s.data,
                            ema_long: l.data,
                            spread: current_spread,
                            momentum: norm_momentum,
                        });
                    }
                }

                prev_spread = Some(current_spread);
            }
        }
    }

    smooth_values(params.smooth_period, result)
}

pub fn atr(period: usize, data: &[stock::Bar]) -> Vec<IndicatorSeries> {
    let mut values = Vec::new();
    if period == 0 || data.len() <= period {
        return values;
    }

    let mut trs = Vec::with_capacity(data.len() - 1);
    for i in 1..data.len() {
        let curr = &data[i];
        let prev_close = data[i - 1].close;
        let tr = (curr.high - curr.low)
            .max((curr.high - prev_close).abs())
            .max((curr.low - prev_close).abs());
        trs.push((curr.timestamp, tr));
    }

    if trs.len() < period {
        return values;
    }

    let mut atr = trs.iter().take(period).map(|(_, tr)| tr).sum::<f64>() / period as f64;
    values.push(IndicatorSeries {
        timestamp: trs[period - 1].0,
        data: atr,
    });

    for &(ts, tr) in &trs[period..] {
        atr = (atr * (period as f64 - 1.0) + tr) / period as f64;
        values.push(IndicatorSeries {
            timestamp: ts,
            data: atr,
        });
    }

    values
}

fn smooth_values(period: usize, raw: Vec<SpreadMomentum>) -> Vec<SpreadMomentum> {
    if period <= 1 || raw.is_empty() {
        return raw;
    }
    let alpha = 2.0 / (period as f64 + 1.0);
    let mut smoothed_mom = raw[0].momentum;
    let mut result = Vec::with_capacity(raw.len());

    for mut item in raw {
        smoothed_mom = (item.momentum - smoothed_mom) * alpha + smoothed_mom;
        item.momentum = smoothed_mom;
        result.push(item);
    }
    result
}
