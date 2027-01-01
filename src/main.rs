mod backtest;
mod bitflyer;
mod config;
mod indicator;
mod plot;
mod position;
mod signal;
mod stock;
mod strategy;

use std::error::Error;

use crate::config::{AccountConfig, StrategyParams};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(|s| s.as_str()).unwrap_or("single");
    let params = StrategyParams::default();
    let account = AccountConfig::default();

    match mode {
        "bf" => {
            let mins: i64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(360);
            let csv_path = "data/bitflyer_fx_btc_1m.csv";

            println!(
                "bitFlyer FX_BTC_JPY から直近 {} 分間の約定履歴を取得中...",
                mins
            );
            let client = bitflyer::BitflyerClient::new("FX_BTC_JPY");
            let fetched_1m = client.fetch_1m_bars(mins)?;
            println!("API取得完了: 1分足 {} 本", fetched_1m.len());

            let all_bars_1m = stock::save_and_merge_csv(csv_path, &fetched_1m)?;

            let bars_5m = stock::resample_bars(&all_bars_1m, 5);
            println!("リサンプリング完了: 5分足 {} 本（累計）", bars_5m.len());

            backtest::run_single(
                &bars_5m,
                &params,
                &account,
                "outputs/bitflyer_fx_btc_jpy.html",
            )?;
        }
        "grid" => {
            let csv_path = args
                .get(2)
                .map(|s| s.as_str())
                .unwrap_or("data/sample_2000.csv");
            let bars = stock::load_from_csv(csv_path)?;
            let bars_5m = stock::resample_bars(&bars, 5);
            backtest::run_sensitivity(&bars_5m, &params);
        }
        "single" | _ => {
            let csv_path = args
                .get(2)
                .map(|s| s.as_str())
                .unwrap_or("data/sample_2000.csv");
            let bars = stock::load_from_csv(csv_path)?;
            let bars_5m = stock::resample_bars(&bars, 5);
            backtest::run_single(
                &bars_5m,
                &params,
                &account,
                "outputs/ema_8_21_atr_norm.html",
            )?;
        }
    }
    Ok(())
}
