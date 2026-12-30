mod indicator;
mod plot;
mod signal;
mod stock;

use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let bars = stock::load_from_csv("data/sample.csv")?;
    let indicator_series = indicator::ema_spread_momentum(&bars);

    let threshold = 0.005;
    let signal = signal::detect_signals(&bars, &indicator_series, threshold);

    plot::export(
        "outputs/sample.png",
        &bars,
        &indicator_series,
        &signal,
        threshold,
    )?;
    Ok(())
}
