mod indicator;
mod plot;
mod stock;

use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let bars = stock::load_from_csv("data/sample.csv")?;
    let indicator_series = indicator::ema_spread_momentum(&bars);

    plot::export("outputs/sample.png", &bars, &indicator_series)?;
    Ok(())
}
