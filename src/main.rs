mod config;
mod indicator;
mod plot;
mod position;
mod signal;
mod stock;
mod strategy;

use std::error::Error;

use crate::{
    config::StrategyParams,
    position::{BacktestSummary, print_trade_history},
};

fn main() -> Result<(), Box<dyn Error>> {
    let params = StrategyParams::default();
    let bars = stock::load_from_csv("data/sample_2000.csv")?;
    let bars_5m = stock::resample_bars(&bars, 5);
    let momentum = indicator::ema_spread_momentum(&bars_5m, &params);

    let signals = signal::detect_signals(&bars_5m, &momentum, &params);

    let trades = strategy::run_strategy(&bars_5m, &momentum, &signals, &params);
    let summary = BacktestSummary::from_trades(&trades);
    summary.print_report(&params);
    print_trade_history(&trades);
    plot::export(
        "outputs/ema_8_21_atr_norm_thr_11_2000.png",
        &bars_5m,
        &momentum,
        &trades,
        &params,
    )?;
    Ok(())
}
