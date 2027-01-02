mod backtest;
mod bitflyer;
mod config;
mod indicator;
mod live;
mod plot;
mod position;
mod signal;
mod stock;
mod strategy;

use std::error::Error;

use crate::{config::{AccountConfig, StrategyParams}, live::executor::LiveConfig};

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(|s| s.as_str()).unwrap_or("single");
    let params = StrategyParams::default();
    let account = AccountConfig::default();

    match mode {
        "live-report" => {
            //   cargo run -- live-report                     -> 全レコード集計
            //   cargo run -- live-report --mode DRY_RUN      -> ドライランのみ集計
            //   cargo run -- live-report --mode REAL         -> 本番トレードのみ集計
            let csv_path = args
                .windows(2)
                .find(|w| w[0] == "--file")
                .map(|w| w[1].as_str())
                .unwrap_or(live::report::DEFAULT_REPORT_CSV);

            let mode_filter = args
                .windows(2)
                .find(|w| w[0] == "--mode")
                .map(|w| w[1].as_str());

            live::report::run_live_report(csv_path, mode_filter)?;
        }
        "live" => {
            //   cargo run -- live                      -> DRY-RUN (デフォルト)
            //   cargo run -- live --dry-run            -> DRY-RUN
            //   cargo run -- live --real               -> 本番モード (要 BITFLYER_API_KEY / SECRET)
            //   cargo run -- live --product BTC_JPY    -> 取引ペア指定 (デフォルト: FX_BTC_JPY)
            let is_real = args.iter().any(|a| a == "--real");
            let product_code = args
                .windows(2)
                .find(|w| w[0] == "--product")
                .map(|w| w[1].clone())
                .unwrap_or_else(|| "FX_BTC_JPY".to_string());

            let params = StrategyParams::default();
            let account = AccountConfig::default();

            let live_cfg = LiveConfig {
                product_code,
                dry_run: !is_real,
                fixed_lot: account.min_lot,
                daily_loss_limit_jpy: account.initial_capital * 0.03, // 20,000円の3% = 600円
                poll_interval_secs: 3,
            };

            if is_real {
                println!(
                    "⚠️  警告: 本番（REAL）モードで起動します。実際に bitFlyer へ注文が送信されます。"
                );
            }

            live::run_live_bot(live_cfg, params, account).await?;
        }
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
