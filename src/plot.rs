use std::error::Error;

use plotly::{
    Bar, Candlestick, Layout, Plot, Scatter,
    common::{DashType, Line, Marker, MarkerSymbol, Mode, Title},
    layout::{Axis, GridPattern, LayoutGrid, RangeSlider, Shape, ShapeLine, ShapeType},
};

use crate::{
    config::StrategyParams,
    indicator,
    position::{PositionSide, TradeRecord},
    stock,
};

struct CandlestickPlot {
    timestamp: Vec<String>,
    open: Vec<f64>,
    high: Vec<f64>,
    low: Vec<f64>,
    close: Vec<f64>,
    volume: Vec<f64>,
}

impl CandlestickPlot {
    fn new() -> Self {
        Self {
            timestamp: Vec::new(),
            open: Vec::new(),
            high: Vec::new(),
            low: Vec::new(),
            close: Vec::new(),
            volume: Vec::new(),
        }
    }
}

struct PlotData {
    x: Vec<String>,
    y: Vec<f64>,
}

impl PlotData {
    fn new() -> Self {
        PlotData {
            x: Vec::new(),
            y: Vec::new(),
        }
    }
}

pub fn export(
    file_path: &str,
    bars: &[stock::Bar],
    momentum: &[indicator::SpreadMomentum],
    trades: &[TradeRecord],
    params: &StrategyParams,
) -> Result<(), Box<dyn Error>> {
    let mut cs = CandlestickPlot::new();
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

    let mut buy = PlotData::new();
    let mut sell = PlotData::new();
    let mut exit = PlotData::new();
    for t in trades {
        let entry_ts = t.entry_time.format("%Y-%m-%d %H:%M:%S").to_string();
        let exit_ts = t.exit_time.format("%Y-%m-%d %H:%M:%S").to_string();
        let offset = t.entry_price * 0.005;

        match t.side {
            PositionSide::Long => {
                buy.x.push(entry_ts);
                buy.y.push(t.entry_price - offset);
            }
            PositionSide::Short => {
                sell.x.push(entry_ts);
                sell.y.push(t.entry_price + offset);
            }
        }

        exit.x.push(exit_ts);
        exit.y.push(t.exit_price);
    }

    let buy_markers = Scatter::new(buy.x, buy.y)
        .mode(Mode::Markers)
        .name("Buy")
        .marker(
            Marker::new()
                .symbol(MarkerSymbol::TriangleUp)
                .size(14)
                .color("#00E676")
                .line(Line::new().color("#000000").width(1.2)),
        );
    let sell_markers = Scatter::new(sell.x, sell.y)
        .mode(Mode::Markers)
        .name("Sell")
        .marker(
            Marker::new()
                .symbol(MarkerSymbol::TriangleDown)
                .size(14)
                .color("#FF1744")
                .line(Line::new().color("#000000").width(1.2)),
        );
    let exit_markers = Scatter::new(exit.x, exit.y)
        .mode(Mode::Markers)
        .name("Exit")
        .marker(
            Marker::new()
                .symbol(MarkerSymbol::X)
                .size(11)
                .color("#2962FF"),
        );

    let mut momentum_plot = PlotData::new();
    let mut ema_short = PlotData::new();
    let mut ema_long = PlotData::new();
    for m in momentum {
        let ts = m.timestamp.format("%Y-%m-%d %H:%M:%S").to_string();
        momentum_plot.x.push(ts.clone());
        momentum_plot.y.push(m.momentum);

        ema_short.x.push(ts.clone());
        ema_short.y.push(m.ema_short);
        ema_long.x.push(ts);
        ema_long.y.push(m.ema_long);
    }
    let ema_short = Scatter::new(ema_short.x, ema_short.y)
        .mode(Mode::Lines)
        .name("EMA Short")
        .line(Line::new().color("#2979FF").width(1.5));
    let ema_long = Scatter::new(ema_long.x, ema_long.y)
        .mode(Mode::Lines)
        .name("EMA Long")
        .line(Line::new().color("#FF9100").width(1.5));

    let indicator = Scatter::new(momentum_plot.x, momentum_plot.y)
        .mode(Mode::Lines)
        .name("Indicator")
        .x_axis("x2")
        .y_axis("y2");

    let volume_bar = Bar::new(cs.timestamp.clone(), cs.volume)
        .name("Volume")
        .x_axis("x3")
        .y_axis("y3");

    let mut equity = PlotData::new();
    let mut cum_pnl = 0.0;
    for t in trades {
        cum_pnl += t.net_pnl;
        equity
            .x
            .push(t.exit_time.format("%Y-%m-%d %H:%M:%S").to_string());
        equity.y.push(cum_pnl);
    }
    if let Some(last_ts) = cs.timestamp.last() {
        equity.x.push(last_ts.clone());
        equity.y.push(cum_pnl);
    }
    let equity_curve = Scatter::new(equity.x, equity.y)
        .mode(Mode::LinesMarkers)
        .name("Equity")
        .line(
            Line::new()
                .color("#00B0FF")
                .width(2.0)
                .shape(plotly::common::LineShape::Hv),
        )
        .marker(Marker::new().size(5).color("#00B0FF"))
        .x_axis("x4")
        .y_axis("y4");

    let mut plot = Plot::new();
    plot.add_trace(Box::new(candlestick));
    plot.add_trace(buy_markers);
    plot.add_trace(sell_markers);
    plot.add_trace(exit_markers);
    plot.add_trace(ema_short);
    plot.add_trace(ema_long);
    plot.add_trace(indicator);
    plot.add_trace(volume_bar);
    plot.add_trace(equity_curve);

    let mut shapes = Vec::new();
    if let (Some(first_ts), Some(last_ts)) = (cs.timestamp.first(), cs.timestamp.last()) {
        shapes.push(create_hline_x2_y2(
            first_ts,
            last_ts,
            0.0,
            "#888888",
            DashType::Dot,
        ));
        shapes.push(create_hline_x2_y2(
            first_ts,
            last_ts,
            params.entry_threshold,
            "#00C853",
            DashType::Dash,
        ));
        shapes.push(create_hline_x2_y2(
            first_ts,
            last_ts,
            -params.entry_threshold,
            "#FF1744",
            DashType::Dash,
        ));

        shapes.push(create_hline_x4_y4(
            first_ts,
            last_ts,
            0.0,
            "#888888",
            DashType::Dash,
        ));
    }

    let layout = Layout::new()
        .title("Price Movement & Volume")
        .height(1100)
        .grid(
            LayoutGrid::new()
                .rows(4)
                .columns(1)
                .pattern(GridPattern::Independent),
        )
        .x_axis(
            Axis::new()
                .domain(&[0.0, 1.0])
                .show_tick_labels(false)
                .range_slider(RangeSlider::new().visible(false)),
        )
        .x_axis2(Axis::new().matches("x").show_tick_labels(false))
        .x_axis3(Axis::new().matches("x").show_tick_labels(false))
        .x_axis4(Axis::new().matches("x"))
        .y_axis(Axis::new().title(Title::from("Price")).domain(&[0.64, 1.0]))
        .y_axis2(
            Axis::new()
                .title(Title::from("EMA Spread Momentum"))
                .domain(&[0.42, 0.60]),
        )
        .y_axis3(
            Axis::new()
                .title(Title::from("Volume"))
                .domain(&[0.22, 0.38]),
        )
        .y_axis4(
            Axis::new()
                .title(Title::from("Cumulative PnL"))
                .domain(&[0.0, 0.18]),
        )
        .shapes(shapes)
        .show_legend(false);
    plot.set_layout(layout);

    plot.write_html(&file_path);
    println!("チャートを保存しました: {}", file_path);
    Ok(())
}

fn create_hline_x2_y2(x0: &str, x1: &str, y: f64, color: &'static str, dash: DashType) -> Shape {
    Shape::new()
        .shape_type(ShapeType::Line)
        .x_ref("x2")
        .y_ref("y2")
        .x0(x0)
        .x1(x1)
        .y0(y)
        .y1(y)
        .line(ShapeLine::new().color(color).width(1.2).dash(dash))
}

fn create_hline_x4_y4(x0: &str, x1: &str, y: f64, color: &'static str, dash: DashType) -> Shape {
    Shape::new()
        .shape_type(ShapeType::Line)
        .x_ref("x4")
        .y_ref("y4")
        .x0(x0)
        .x1(x1)
        .y0(y)
        .y1(y)
        .line(ShapeLine::new().color(color).width(1.2).dash(dash))
}
