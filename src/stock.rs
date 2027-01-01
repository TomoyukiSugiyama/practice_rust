use std::collections::BTreeMap;
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::Deserialize;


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

pub fn save_and_merge_csv(path: &str, new_bars: &[Bar]) -> Result<Vec<Bar>, Box<dyn std::error::Error>> {
    let mut map: BTreeMap<DateTime<Utc>, Bar> = BTreeMap::new();

    if Path::new(path).exists() {
        if let Ok(existing_bars) = load_from_csv(path) {
            for b in existing_bars {
                map.insert(b.timestamp, b);
            }
        }
    } else if let Some(parent) = Path::new(path).parent() {
        fs::create_dir_all(parent)?;
    }

    let before_count = map.len();

    for b in new_bars {
        map.insert(b.timestamp, b.clone());
    }

    let merged: Vec<Bar> = map.into_values().collect();
    let added_count = merged.len().saturating_sub(before_count);

    let file = File::create(path)?;
    let mut writer = BufWriter::new(file);
    writeln!(writer, "timestamp,open,high,low,close,volume")?;

    for b in &merged {
        writeln!(
            writer,
            "{},{:.2},{:.2},{:.2},{:.2},{:.8}",
            b.timestamp.timestamp(),
            b.open,
            b.high,
            b.low,
            b.close,
            b.volume
        )?;
    }
    writer.flush()?;

    println!(
        "CSV保存完了: {}（新規追加: +{}本 / 累計: {}本）",
        path,
        added_count,
        merged.len()
    );

    Ok(merged)
}