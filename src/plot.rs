use std::error::Error;

use plotly::{
    Bar, Candlestick, ImageFormat, Layout, Plot,
    common::Title,
    layout::{Axis, GridPattern, LayoutGrid, RangeSlider},
};

use crate::stock;

struct CandlestickRaw {
    timestamp: Vec<String>,
    open: Vec<f32>,
    high: Vec<f32>,
    low: Vec<f32>,
    close: Vec<f32>,
    volume: Vec<f32>,
}

impl CandlestickRaw {
    fn new() -> Self {
        CandlestickRaw {
            timestamp: Vec::new(),
            open: Vec::new(),
            high: Vec::new(),
            low: Vec::new(),
            close: Vec::new(),
            volume: Vec::new(),
        }
    }
}

pub fn export(file_path: &str, bars: &[stock::Bar]) -> Result<(), Box<dyn Error>> {
    let mut cs = CandlestickRaw::new();
    for bar in bars {
        cs.timestamp
            .push(bar.timestamp.format("%Y-%m-%d %H:%M:%S").to_string());
        cs.open.push(bar.open);
        cs.high.push(bar.high);
        cs.low.push(bar.low);
        cs.close.push(bar.close);
        cs.volume.push(bar.volume);
    }

    let candlestick =
        Candlestick::new(cs.timestamp.clone(), cs.open, cs.high, cs.low, cs.close).name("Price");

    let volume_bar = Bar::new(cs.timestamp, cs.volume)
        .name("Volume")
        .x_axis("x2")
        .y_axis("y2");

    let mut plot = Plot::new();
    plot.add_trace(Box::new(candlestick));
    plot.add_trace(volume_bar);

    let layout = Layout::new()
        .title("Price Movement & Volume")
        .grid(
            LayoutGrid::new()
                .rows(2)
                .columns(1)
                .pattern(GridPattern::Independent),
        )
        .x_axis(
            Axis::new()
                .domain(&[0.0, 1.0])
                .range_slider(RangeSlider::new().visible(false)),
        )
        .y_axis(Axis::new().title(Title::from("Price")).domain(&[0.30, 1.0]))
        .y_axis2(
            Axis::new()
                .title(Title::from("Volume"))
                .domain(&[0.0, 0.25]),
        )
        .show_legend(false);
    plot.set_layout(layout);

    plot.write_image(file_path, ImageFormat::PNG, 1280, 1280, 1.0)
}
