use std::error::Error;

use plotly::{
    Bar, Candlestick, ImageFormat, Layout, Plot, Scatter,
    common::{DashType, Line, Marker, MarkerSymbol, Mode, Title},
    layout::{Axis, GridPattern, LayoutGrid, RangeSlider, Shape, ShapeLine, ShapeType},
};

use crate::{
    indicator,
    position::{PositionSide, TradeRecord},
    stock,
};

struct CandlestickRaw {
    timestamp: Vec<String>,
    open: Vec<f64>,
    high: Vec<f64>,
    low: Vec<f64>,
    close: Vec<f64>,
    volume: Vec<f64>,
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

struct IndicatorSeriesRaw {
    timestamp: Vec<String>,
    data: Vec<f64>,
}

impl IndicatorSeriesRaw {
    fn new() -> Self {
        IndicatorSeriesRaw {
            timestamp: Vec::new(),
            data: Vec::new(),
        }
    }
}

struct TradeRaw {
    buy_x: Vec<String>,
    buy_y: Vec<f64>,
    sell_x: Vec<String>,
    sell_y: Vec<f64>,
    exit_x: Vec<String>,
    exit_y: Vec<f64>,
}

impl TradeRaw {
    fn new() -> Self {
        TradeRaw {
            buy_x: Vec::new(),
            buy_y: Vec::new(),
            sell_x: Vec::new(),
            sell_y: Vec::new(),
            exit_x: Vec::new(),
            exit_y: Vec::new(),
        }
    }
}

struct EquityRaw {
    equity_x: Vec<String>,
    equity_y: Vec<f64>,
}

impl EquityRaw {
    fn new() -> Self {
        EquityRaw {
            equity_x: Vec::new(),
            equity_y: Vec::new(),
        }
    }
}

pub fn export(
    file_path: &str,
    bars: &[stock::Bar],
    is: &[indicator::SpreadMomentum],
    threshold: f64,
    trades: &[TradeRecord],
) -> Result<(), Box<dyn Error>> {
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

    let mut trade_raw = TradeRaw::new();
    for t in trades {
        let entry_ts = t.entry_time.format("%Y-%m-%d %H:%M:%S").to_string();
        let exit_ts = t.exit_time.format("%Y-%m-%d %H:%M:%S").to_string();
        let offset = t.entry_price * 0.005;

        match t.side {
            PositionSide::Long => {
                trade_raw.buy_x.push(entry_ts);
                trade_raw.buy_y.push(t.entry_price - offset);
            }
            PositionSide::Short => {
                trade_raw.sell_x.push(entry_ts);
                trade_raw.sell_y.push(t.entry_price + offset);
            }
        }

        trade_raw.exit_x.push(exit_ts);
        trade_raw.exit_y.push(t.exit_price);
    }

    let buy_markers = Scatter::new(trade_raw.buy_x, trade_raw.buy_y)
        .mode(Mode::Markers)
        .name("Buy")
        .marker(
            Marker::new()
                .symbol(MarkerSymbol::TriangleUp)
                .size(14)
                .color("#00E676")
                .line(Line::new().color("#000000").width(1.2)),
        );
    let sell_markers = Scatter::new(trade_raw.sell_x, trade_raw.sell_y)
        .mode(Mode::Markers)
        .name("Sell")
        .marker(
            Marker::new()
                .symbol(MarkerSymbol::TriangleDown)
                .size(14)
                .color("#FF1744")
                .line(Line::new().color("#000000").width(1.2)),
        );
    let exit_markers = Scatter::new(trade_raw.exit_x, trade_raw.exit_y)
        .mode(Mode::Markers)
        .name("Exit")
        .marker(
            Marker::new()
                .symbol(MarkerSymbol::X)
                .size(11)
                .color("#2962FF"),
        );

    let mut is_raw = IndicatorSeriesRaw::new();
    for p in is {
        is_raw
            .timestamp
            .push(p.timestamp.format("%Y-%m-%d %H:%M:%S").to_string());
        is_raw.data.push(p.momentum);
    }
    let indicator = Scatter::new(is_raw.timestamp, is_raw.data)
        .mode(Mode::Lines)
        .name("Indicator")
        .x_axis("x2")
        .y_axis("y2");

    let volume_bar = Bar::new(cs.timestamp.clone(), cs.volume)
        .name("Volume")
        .x_axis("x3")
        .y_axis("y3");

    let mut equity_raw = EquityRaw::new();
    let mut cum_pnl = 0.0;
    for t in trades {
        cum_pnl += t.net_pnl;
        equity_raw
            .equity_x
            .push(t.exit_time.format("%Y-%m-%d %H:%M:%S").to_string());
        equity_raw.equity_y.push(cum_pnl);
    }
    if let Some(last_ts) = cs.timestamp.last() {
        equity_raw.equity_x.push(last_ts.clone());
        equity_raw.equity_y.push(cum_pnl);
    }
    let equity_curve = Scatter::new(equity_raw.equity_x, equity_raw.equity_y)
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
            threshold,
            "#00C853",
            DashType::Dash,
        ));
        shapes.push(create_hline_x2_y2(
            first_ts,
            last_ts,
            -threshold,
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
        .grid(
            LayoutGrid::new()
                .rows(3)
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

    plot.write_image(file_path, ImageFormat::PNG, 8000, 1500, 1.0)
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
