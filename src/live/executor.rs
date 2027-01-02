use anyhow::{anyhow, Result};
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

use crate::{
    config::{AccountConfig, StrategyParams},
    indicator,
    live::client::BitflyerClient,
    position::{ExitReason, PositionSide, PositionState},
    signal::{self, SignalSide},
    stock::Bar,
    strategy::{StrategyAction, StrategyEngine},
};

const LIVE_TRADES_CSV_PATH: &str = "outputs/live_trades.csv";

fn to_jst(dt: DateTime<Utc>) -> DateTime<FixedOffset> {
    let jst = FixedOffset::east_opt(9 * 3600).unwrap();
    dt.with_timezone(&jst)
}

#[derive(Debug, Clone)]
pub struct LiveConfig {
    pub product_code: String,
    pub dry_run: bool,
    pub fixed_lot: f64,
    pub daily_loss_limit_jpy: f64,
    pub poll_interval_secs: u64,
}

impl Default for LiveConfig {
    fn default() -> Self {
        Self {
            product_code: "FX_BTC_JPY".to_string(),
            dry_run: true,
            fixed_lot: 0.001,
            daily_loss_limit_jpy: 600.0,
            poll_interval_secs: 3,
        }
    }
}

pub struct LiveExecutor {
    pub live_cfg: LiveConfig,
    pub params: StrategyParams,
    pub engine: StrategyEngine,
    pub current_day: NaiveDate,
    pub daily_pnl: f64,
    pub total_pnl: f64,
    pub trade_count: usize,
    pub win_count: usize,
    pub halted_today: bool,
}

impl LiveExecutor {
    pub fn new(live_cfg: LiveConfig, params: StrategyParams, _account: AccountConfig) -> Self {
        Self {
            live_cfg,
            params,
            engine: StrategyEngine::new(),
            current_day: to_jst(Utc::now()).date_naive(),
            daily_pnl: 0.0,
            total_pnl: 0.0,
            trade_count: 0,
            win_count: 0,
            halted_today: false,
        }
    }

    pub async fn initialize(&mut self, client: &BitflyerClient) -> Result<()> {
        if self.live_cfg.dry_run {
            println!("[Executor] モード: DRY-RUN（仮想トレード・注文送信なし）");
            println!("[Executor] 記録先: {}", LIVE_TRADES_CSV_PATH);
            return Ok(());
        }

        if !client.has_credentials() {
            return Err(anyhow!(
                "本番モードには BITFLYER_API_KEY と BITFLYER_API_SECRET の設定が必要です"
            ));
        }

        let collateral = client.get_collateral().await?;
        println!(
            "[Executor] モード: REAL（本番稼働） | 預入証拠金: {:.0} JPY | 維持率: {:.1}%",
            collateral.collateral,
            collateral.keep_rate * 100.0
        );
        println!("[Executor] 記録先: {}", LIVE_TRADES_CSV_PATH);

        let positions = client.get_positions().await?;
        if !positions.is_empty() {
            return Err(anyhow!(
                "起動時に既存の建玉が {} 件存在します（二重発注防止のため手動決済後に起動してください）: {:?}",
                positions.len(),
                positions
            ));
        }

        Ok(())
    }

    pub async fn on_bar_closed(&mut self, client: &BitflyerClient, bars: &[Bar]) -> Result<()> {
        let Some(curr_bar) = bars.last() else {
            return Ok(());
        };

        let bar_jst = to_jst(curr_bar.timestamp);
        let bar_day = bar_jst.date_naive();
        if bar_day != self.current_day {
            println!(
                "[Executor] 日付変更(JST) ({} -> {}): 日次損益({:+.1} JPY)をリセット",
                self.current_day, bar_day, self.daily_pnl
            );
            self.current_day = bar_day;
            self.daily_pnl = 0.0;
            self.halted_today = false;
        }

        let momentum = indicator::ema_spread_momentum(bars, &self.params);
        if momentum.len() < 3 {
            return Ok(());
        }

        let signals = signal::detect_signals(bars, &momentum, &self.params);
        let latest_signal = signals
            .last()
            .filter(|s| s.timestamp == curr_bar.timestamp)
            .map(|s| &s.side);

        let m_len = momentum.len();
        let prev2 = &momentum[m_len - 3];
        let prev1 = &momentum[m_len - 2];
        let curr_m = &momentum[m_len - 1];

        println!(
            "[Bar {} JST] Close: {:.0} | Mom: {:+.5} | ATR: {:.3}% | Sig: {:?} | Pos: {} (CD:{})",
            bar_jst.format("%Y-%m-%d %H:%M"),
            curr_bar.close,
            curr_m.momentum,
            curr_m.atr_pct * 100.0,
            latest_signal,
            self.position_label(),
            self.engine.cooldown_bars
        );

        let action = self.engine.evaluate_bar(
            curr_bar,
            prev2,
            prev1,
            curr_m,
            latest_signal,
            &self.params,
            !self.halted_today,
        );

        match action {
            StrategyAction::None => {}
            StrategyAction::Enter { side, raw_price } => {
                let lot = self.live_cfg.fixed_lot;
                let order_side = match side {
                    SignalSide::Buy => "BUY",
                    SignalSide::Sell => "SELL",
                };
                let exec_price = self
                    .execute_order(client, order_side, lot, raw_price)
                    .await?;

                self.engine
                    .on_entered(side, exec_price, curr_bar.timestamp, lot);

                let tag = match side {
                    SignalSide::Buy => "ENTRY LONG ",
                    SignalSide::Sell => "ENTRY SHORT",
                };
                println!("  >>> [{}] {:.3} BTC @ {:.0} JPY", tag, lot, exec_price);
            }
            StrategyAction::Exit {
                pos_side,
                entry_price,
                entry_time,
                size,
                raw_exit_price,
                reason,
            } => {
                let order_side = match pos_side {
                    PositionSide::Long => "SELL",
                    PositionSide::Short => "BUY",
                };
                let exec_price = self
                    .execute_order(client, order_side, size, curr_bar.close.min(raw_exit_price).max(curr_bar.close))
                    .await?;

                let reason_str = match reason {
                    ExitReason::StopLoss => "StopLoss",
                    ExitReason::MomentumExit => "MomentumExit",
                };

                self.record_close(
                    pos_side,
                    entry_time,
                    entry_price,
                    curr_bar.timestamp,
                    exec_price,
                    size,
                    reason_str,
                );
                self.engine.on_exited();
                self.check_kill_switch(client).await?;
            }
        }

        Ok(())
    }

    async fn execute_order(
        &self,
        client: &BitflyerClient,
        side: &str,
        size: f64,
        fallback_price: f64,
    ) -> Result<f64> {
        if self.live_cfg.dry_run {
            let fill_price = if side == "BUY" {
                self.params.exec_buy_plice(fallback_price)
            } else {
                self.params.exec_sell_plice(fallback_price)
            };
            println!(
                "  [DRY-RUN ORDER] {} {:.3} BTC @ {:.1} JPY (slippage {:.3}%)",
                side,
                size,
                fill_price,
                self.params.slippage_rate * 100.0
            );
            return Ok(fill_price);
        }

        let res = client.send_market_order(side, size).await?;
        println!(
            "  [REAL ORDER SENT] {} {:.3} BTC | acceptance_id: {}",
            side, size, res.child_order_acceptance_id
        );

        match client.get_ticker().await {
            Ok(ticker) => Ok(if side == "BUY" {
                ticker.best_ask
            } else {
                ticker.best_bid
            }),
            Err(_) => Ok(fallback_price),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn record_close(
        &mut self,
        pos_side: PositionSide,
        entry_time: DateTime<Utc>,
        entry_price: f64,
        exit_time: DateTime<Utc>,
        exit_price: f64,
        size: f64,
        reason: &str,
    ) {
        let (side_label, gross_pnl) = match pos_side {
            PositionSide::Long => ("LONG", (exit_price - entry_price) * size),
            PositionSide::Short => ("SHORT", (entry_price - exit_price) * size),
        };
        let fee = self.params.calc_round_trip_fee(entry_price, exit_price) * size;
        let net_pnl = gross_pnl - fee;

        self.daily_pnl += net_pnl;
        self.total_pnl += net_pnl;
        self.trade_count += 1;
        if net_pnl > 0.0 {
            self.win_count += 1;
        }

        let win_rate = (self.win_count as f64 / self.trade_count as f64) * 100.0;
        println!(
            "  <<< [CLOSE {:<5}] {:.0} -> {:.0} | PnL: {:+.2} JPY [{}] | Daily: {:+.2} | Total: {:+.2} (WR: {:.1}%)",
            side_label,
            entry_price,
            exit_price,
            net_pnl,
            reason,
            self.daily_pnl,
            self.total_pnl,
            win_rate
        );

        if let Err(e) = self.append_trade_csv(
            side_label,
            entry_time,
            entry_price,
            exit_time,
            exit_price,
            size,
            gross_pnl,
            fee,
            net_pnl,
            reason,
        ) {
            eprintln!("[Executor Warning] CSV保存に失敗しました: {:#}", e);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn append_trade_csv(
        &self,
        side: &str,
        entry_time: DateTime<Utc>,
        entry_price: f64,
        exit_time: DateTime<Utc>,
        exit_price: f64,
        size: f64,
        gross_pnl: f64,
        fee: f64,
        net_pnl: f64,
        reason: &str,
    ) -> Result<()> {
        let path = Path::new(LIVE_TRADES_CSV_PATH);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let is_new_file = !path.exists() || fs::metadata(path).map(|m| m.len() == 0).unwrap_or(true);
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;

        if is_new_file {
            writeln!(
                file,
                "mode,product_code,side,entry_time_jst,entry_price,exit_time_jst,exit_price,size,gross_pnl,fee,net_pnl,cumulative_pnl,exit_reason"
            )?;
        }

        let mode = if self.live_cfg.dry_run {
            "DRY_RUN"
        } else {
            "REAL"
        };
        let entry_jst = to_jst(entry_time).format("%Y-%m-%d %H:%M:%S");
        let exit_jst = to_jst(exit_time).format("%Y-%m-%d %H:%M:%S");

        writeln!(
            file,
            "{},{},{},{},{:.2},{},{:.2},{:.4},{:.4},{:.4},{:.4},{:.4},{}",
            mode,
            self.live_cfg.product_code,
            side,
            entry_jst,
            entry_price,
            exit_jst,
            exit_price,
            size,
            gross_pnl,
            fee,
            net_pnl,
            self.total_pnl,
            reason
        )?;

        Ok(())
    }

    async fn check_kill_switch(&mut self, client: &BitflyerClient) -> Result<()> {
        if self.daily_pnl <= -self.live_cfg.daily_loss_limit_jpy {
            self.halted_today = true;
            println!(
                "  !!! [KILL SWITCH ACTIVATED] 本日の損失 ({:+.2} JPY) が上限 (-{:.0} JPY) に達したため本日の新規取引を停止します !!!",
                self.daily_pnl, self.live_cfg.daily_loss_limit_jpy
            );
            if !self.live_cfg.dry_run {
                let _ = client.cancel_all_orders().await;
            }
        }
        Ok(())
    }

    pub fn position_label(&self) -> String {
        match &self.engine.state {
            PositionState::Flat => "FLAT".to_string(),
            PositionState::Long { entry_price, .. } => format!("LONG@{:.0}", entry_price),
            PositionState::Short { entry_price, .. } => format!("SHORT@{:.0}", entry_price),
        }
    }
}
