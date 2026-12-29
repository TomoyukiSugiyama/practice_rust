mod indicator;
mod plot;
mod stock;
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let bars = stock::load_from_csv("data/sample.csv")?;
    let period = 10;
    let indicator_series = indicator::ema(period, &bars);

    plot::export("outputs/sample.png", &bars, &indicator_series)?;
    Ok(())
}
