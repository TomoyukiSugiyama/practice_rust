mod plot;
mod stock;
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let bars = stock::load_from_csv("data/sample.csv")?;

    plot::export("outputs/sample.png", &bars)?;
    Ok(())
}
