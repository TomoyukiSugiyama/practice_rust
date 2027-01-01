mod config;
mod indicator;
mod plot;
mod position;
mod signal;
mod stock;
mod strategy;
mod backtest;

use std::error::Error;

use crate::config::StrategyParams;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(|s| s.as_str()).unwrap_or("single");
    let csv_path = args.get(2).map(|s| s.as_str()).unwrap_or("data/sample_2000.csv");

    let bars = stock::load_from_csv(csv_path)?;
    let bars_5m = stock::resample_bars(&bars, 5);
    let params = StrategyParams::default();

    match mode {
        "grid" => {
            backtest::run_sensitivity(&bars_5m, &params);
        }
        "single" | _ => {
            backtest::run_single(
                &bars_5m,
                &params,
                "outputs/ema_8_21_atr_norm.png",
            )?;
        }
    }
    Ok(())
}

