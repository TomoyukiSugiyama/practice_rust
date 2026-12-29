use std::error::Error;

use chrono::{DateTime, Utc};
use serde::Deserialize;

fn main() -> Result<(), Box<dyn Error>> {
    let bars = load_from_csv("data/sample.csv")?;

    for bar in bars {
        println!("{:?}", bar);
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct Bar {
    #[serde(with = "chrono::serde::ts_seconds")]
    timestamp: DateTime<Utc>,
    open: f32,
    high: f32,
    low: f32,
    close: f32,
    volume: f32,
}

fn load_from_csv(file_path: &str) -> Result<Vec<Bar>, Box<dyn Error>> {
    let mut reader = csv::Reader::from_path(file_path)?;
    let mut bars = Vec::new();

    for res in reader.deserialize() {
        let bar = res?;
        bars.push(bar);
    }

    Ok(bars)
}
