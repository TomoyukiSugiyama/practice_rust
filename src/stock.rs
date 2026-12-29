use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::error::Error;

#[derive(Debug, Deserialize)]
pub struct Bar {
    #[serde(with = "chrono::serde::ts_seconds")]
    pub timestamp: DateTime<Utc>,
    pub open: f32,
    pub high: f32,
    pub low: f32,
    pub close: f32,
    pub volume: f32,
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
