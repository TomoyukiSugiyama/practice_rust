mod indicator;
mod plot;
mod position;
mod signal;
mod stock;
mod strategy;

use std::error::Error;

use crate::position::{BacktestSummary, print_trade_history};

fn main() -> Result<(), Box<dyn Error>> {
    let bars = stock::load_from_csv("data/sample_2000.csv")?;
    let bars_5m = stock::resample_bars(&bars, 5);
    let momentum = indicator::ema_spread_momentum(&bars_5m);

    let threshold = 0.08;
    let signals = signal::detect_signals(&bars_5m, &momentum, threshold);

    // TODO: Stop Loss は固定値で ATR を使っていない
    let config = strategy::StrategyConfig {
        exit_threshold: 0.000,
        stop_loss_pct: 0.035,
        fee_rate: 0.0005,
        slippage_rate: 0.0002,
    };
    let trades = strategy::run_strategy(&bars_5m, &momentum, &signals, &config);
    let summary = BacktestSummary::from_trades(&trades);
    summary.print_report();
    print_trade_history(&trades);
    plot::export("outputs/ema_8_21_atr_norm_thr_11_2000.png", &bars_5m, &momentum, threshold, &trades)?;
    Ok(())
}
