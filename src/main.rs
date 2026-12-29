use std::error::Error;

use chrono::{DateTime, Utc};
use plotly::{Candlestick, ImageFormat, Plot};
use serde::Deserialize;

fn main() -> Result<(), Box<dyn Error>> {
    let bars = load_from_csv("data/sample.csv")?;

    export("outputs/sample.png", &bars)?;
    Ok(())
}

#[derive(Debug, Deserialize)]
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

struct CandleStick {
    timestamp: Vec<String>,
    open: Vec<f32>,
    high: Vec<f32>,
    low: Vec<f32>,
    close: Vec<f32>,
    volume: Vec<f32>,
}

impl CandleStick {
    fn new() -> Self {
        CandleStick {
            timestamp: Vec::new(),
            open: Vec::new(),
            high: Vec::new(),
            low: Vec::new(),
            close: Vec::new(),
            volume: Vec::new(),
        }
    }
}

fn export(file_path: &str, bars: &[Bar]) -> Result<(), Box<dyn Error>> {
    let mut cs = CandleStick::new();
    for bar in bars {
        cs.timestamp.push(bar.timestamp.to_string());
        cs.open.push(bar.open);
        cs.high.push(bar.high);
        cs.low.push(bar.low);
        cs.close.push(bar.close);
        cs.volume.push(bar.volume);
    }

    let trace = Candlestick::new(cs.timestamp, cs.open, cs.high, cs.low, cs.close);
    let mut plot = Plot::new();
    plot.add_trace(trace);

    plot.write_image(file_path, ImageFormat::PNG, 1280, 900, 1.0)
}
