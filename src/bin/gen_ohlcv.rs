use chrono::{FixedOffset, TimeZone};
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use std::env;

fn round2(val: f64) -> f64 {
    (val * 100.0).round() / 100.0
}

// cargo run --bin gen_ohlcv
// cargo run --quiet --bin gen_ohlcv -- 200 > data/sample_200.csv
fn main() {
    let args: Vec<String> = env::args().collect();
    let count: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(50);

    if count == 0 {
        return;
    }

    let jst = FixedOffset::east_opt(9 * 3600).expect("Invalid timezone offset");
    let dt = jst
        .with_ymd_and_hms(2026, 12, 29, 17, 28, 0)
        .single()
        .expect("Invalid datetime");
    let end_ts = dt.timestamp();

    let mut rng = StdRng::seed_from_u64(42);

    println!("timestamp,open,high,low,close,volume");

    let mut price: f64 = 4.58;

    for i in 0..count {
        let ts = end_ts - ((count - 1 - i) as i64) * 60;
        let open_p = round2(price);

        let change = rng.random_range(-0.08..=0.08);
        let close_p = round2((open_p + change).max(0.01));

        let high_p = round2(open_p.max(close_p) + rng.random_range(0.0..=0.05));
        let low_p = round2((open_p.min(close_p) - rng.random_range(0.0..=0.05)).max(0.01));
        let vol = round2(rng.random_range(10.0..=1500.0));

        println!(
            "{},{:.2},{:.2},{:.2},{:.2},{:.2}",
            ts, open_p, high_p, low_p, close_p, vol
        );

        price = close_p;
    }
}
