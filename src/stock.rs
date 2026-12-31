use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::error::Error;

#[derive(Debug, Clone, Deserialize)]
pub struct Bar {
    #[serde(with = "chrono::serde::ts_seconds")]
    pub timestamp: DateTime<Utc>,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

pub fn load_from_csv(file_path: &str) -> Result<Vec<Bar>, Box<dyn Error>> {
    let mut reader = csv::Reader::from_path(file_path)?;
    let mut bars = Vec::new();

    for res in reader.deserialize() {
        let bar = res?;
        bars.push(bar);
    }

    Ok(bars)
}

pub fn resample_bars(bars: &[Bar], timeframe_minutes: i64) -> Vec<Bar> {
    let mut resampled = Vec::new();
    let mut current_bucket: Option<i64> = None;
    let mut agg_bar: Option<Bar> = None;

    for b in bars {
        let bucket = b.timestamp.timestamp() / (timeframe_minutes * 60);
        match current_bucket {
            Some(curr) if curr == bucket => {
                if let Some(ref mut agg) = agg_bar {
                    agg.high = agg.high.max(b.high);
                    agg.low = agg.low.min(b.low);
                    agg.close = b.close;
                    agg.volume += b.volume;
                }
            }
            _ => {
                if let Some(agg) = agg_bar.take() {
                    resampled.push(agg);
                }
                current_bucket = Some(bucket);
                agg_bar = Some(b.clone());
            }
        }
    }
    if let Some(agg) = agg_bar {
        resampled.push(agg);
    }
    resampled
}
