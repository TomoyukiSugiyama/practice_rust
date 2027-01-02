pub mod bar_builder;
pub mod client;
pub mod executor;
pub mod report;

use anyhow::Result;
use std::time::Duration;
use tokio::time::sleep;

use crate::{
    config::{AccountConfig, StrategyParams},
    live::{
        bar_builder::LiveBarBuilder,
        client::BitflyerClient,
        executor::{LiveConfig, LiveExecutor},
    },
};

pub async fn run_live_bot(
    live_cfg: LiveConfig,
    params: StrategyParams,
    account: AccountConfig,
) -> Result<()> {
    println!("========================================");
    println!("      TRADE BOT LIVE ENGINE START       ");
    println!("========================================");
    println!("Product      : {}", live_cfg.product_code);
    println!(
        "Mode         : {}",
        if live_cfg.dry_run {
            "DRY-RUN (仮想売買)"
        } else {
            "REAL (本番実弾)"
        }
    );
    println!("Fixed Lot    : {:.3} BTC", live_cfg.fixed_lot);
    println!(
        "Daily Limit  : -{:.0} JPY (Kill Switch)",
        live_cfg.daily_loss_limit_jpy
    );
    println!("========================================");

    let client = BitflyerClient::from_env(&live_cfg.product_code)?;
    let mut executor = LiveExecutor::new(live_cfg.clone(), params, account);
    executor.initialize(&client).await?;

    let mut bar_builder = LiveBarBuilder::new(100);
    bar_builder.warmup(&client, 50, 40).await?;

    let poll_duration = Duration::from_secs(live_cfg.poll_interval_secs);

    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                println!("\n[System] Ctrl+C を検知しました。安全終了します...");
                println!(
                    "[Summary] Trades: {} | Wins: {} | Total Net PnL: {:+.2} JPY | Pos: {}",
                    executor.trade_count,
                    executor.win_count,
                    executor.total_pnl,
                    executor.position_label()
                );
                if !live_cfg.dry_run && executor.position_label() != "FLAT" {
                    println!("⚠️ 警告: 本番建玉が残っています。必要に応じて手動または決済処理を行ってください。");
                }
                break;
            }
            _ = sleep(poll_duration) => {
                match bar_builder.poll_and_update(&client).await {
                    Ok(Some(_closed_bar)) => {
                        let bars = bar_builder.bars();
                        if let Err(e) = executor.on_bar_closed(&client, &bars).await {
                            eprintln!("[Executor Error] 判定・発注処理中にエラー: {:#}", e);
                        }
                    }
                    Ok(None) => {
                    }
                    Err(e) => {
                        eprintln!("[BarBuilder Error] 約定取得エラー (次周期リトライ): {:#}", e);
                    }
                }
            }
        }
    }

    Ok(())
}
