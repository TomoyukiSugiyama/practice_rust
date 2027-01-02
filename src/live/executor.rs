use anyhow::{Result, anyhow};
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

use crate::{
    config::{AccountConfig, StrategyParams},
    indicator::{self, SpreadMomentum},
    live::client::BitflyerClient,
    position::PositionState,
    signal::{self, SignalSide},
    stock::Bar,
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
    pub fixed_lot: f64,            // 確定した最適ロット: 0.001 BTC
    pub daily_loss_limit_jpy: f64, // 日次キルスイッチ上限 (例: 600.0 JPY = 資金20,000円の3%)
    pub poll_interval_secs: u64,   // 約定ポーリング間隔 (例: 3秒)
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
    pub state: PositionState,
    pub bars_since_exit: usize,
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
            state: PositionState::Flat,
            bars_since_exit: 999,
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
            println!(
                "[Executor] インジケーター計算データ不足 (len={})",
                momentum.len()
            );
            return Ok(());
        }

        let signals = signal::detect_signals(bars, &momentum, &self.params);
        let latest_signal = signals
            .last()
            .filter(|s| s.timestamp == curr_bar.timestamp)
            .map(|s| match s.side {
                SignalSide::Buy => "BUY",
                SignalSide::Sell => "SELL",
            });

        let m_len = momentum.len();
        let prev2 = &momentum[m_len - 3];
        let prev1 = &momentum[m_len - 2];
        let curr_m = &momentum[m_len - 1];

        println!(
            "[Bar {} JST] Close: {:.0} | Mom: {:+.5} | ATR: {:.3}% | Sig: {:?} | Pos: {}",
            bar_jst.format("%Y-%m-%d %H:%M"),
            curr_bar.close,
            curr_m.momentum,
            curr_m.atr_pct * 100.0,
            latest_signal,
            self.position_label()
        );

        match &self.state {
            PositionState::Long {
                entry_price,
                entry_time,
                size,
            } => {
                let entry_price = *entry_price;
                let entry_time = *entry_time;
                let size = *size;

                let sl_price = entry_price * (1.0 - self.params.stop_loss_pct);
                let is_stop_loss = curr_bar.low <= sl_price;
                let is_take_profit = self.check_take_profit_long(prev2, prev1, curr_m);
                let is_reverse = latest_signal == Some("SELL");

                if is_stop_loss || is_take_profit || is_reverse {
                    let reason = if is_stop_loss {
                        "StopLoss"
                    } else if is_take_profit {
                        "TakeProfit"
                    } else {
                        "ReverseSignal"
                    };

                    let exit_price = self
                        .execute_order(client, "SELL", size, curr_bar.close)
                        .await?;
                    self.record_close(
                        true,
                        entry_time,
                        entry_price,
                        curr_bar.timestamp,
                        exit_price,
                        size,
                        reason,
                    );
                    self.state = PositionState::Flat;
                    self.bars_since_exit = 0;

                    self.check_kill_switch(client).await?;

                    if !is_stop_loss && !self.halted_today && is_reverse {
                        let lot = self.live_cfg.fixed_lot;
                        let new_entry = self
                            .execute_order(client, "SELL", lot, curr_bar.close)
                            .await?;
                        self.state = PositionState::Short {
                            entry_price: new_entry,
                            entry_time: curr_bar.timestamp,
                            size: lot,
                        };
                        println!("  >>> [ENTRY SHORT] {:.3} BTC @ {:.0} JPY", lot, new_entry);
                    }
                    return Ok(());
                }
            }
            PositionState::Short {
                entry_price,
                entry_time,
                size,
            } => {
                let entry_price = *entry_price;
                let entry_time = *entry_time;
                let size = *size;

                let sl_price = entry_price * (1.0 + self.params.stop_loss_pct);
                let is_stop_loss = curr_bar.high >= sl_price;
                let is_take_profit = self.check_take_profit_short(prev2, prev1, curr_m);
                let is_reverse = latest_signal == Some("BUY");

                if is_stop_loss || is_take_profit || is_reverse {
                    let reason = if is_stop_loss {
                        "StopLoss"
                    } else if is_take_profit {
                        "TakeProfit"
                    } else {
                        "ReverseSignal"
                    };

                    let exit_price = self
                        .execute_order(client, "BUY", size, curr_bar.close)
                        .await?;
                    self.record_close(
                        false,
                        entry_time,
                        entry_price,
                        curr_bar.timestamp,
                        exit_price,
                        size,
                        reason,
                    );
                    self.state = PositionState::Flat;
                    self.bars_since_exit = 0;

                    self.check_kill_switch(client).await?;

                    if !is_stop_loss && !self.halted_today && is_reverse {
                        let lot = self.live_cfg.fixed_lot;
                        let new_entry = self
                            .execute_order(client, "BUY", lot, curr_bar.close)
                            .await?;
                        self.state = PositionState::Long {
                            entry_price: new_entry,
                            entry_time: curr_bar.timestamp,
                            size: lot,
                        };
                        println!("  >>> [ENTRY LONG ] {:.3} BTC @ {:.0} JPY", lot, new_entry);
                    }
                    return Ok(());
                }
            }
            PositionState::Flat => {
                self.bars_since_exit += 1;

                if self.halted_today {
                    return Ok(());
                }

                if self.bars_since_exit < self.params.cooldown_bars {
                    return Ok(());
                }

                if let Some(sig) = latest_signal {
                    let lot = self.live_cfg.fixed_lot;
                    let exec_price = self.execute_order(client, sig, lot, curr_bar.close).await?;

                    if sig == "BUY" {
                        self.state = PositionState::Long {
                            entry_price: exec_price,
                            entry_time: curr_bar.timestamp,
                            size: lot,
                        };
                        println!("  >>> [ENTRY LONG ] {:.3} BTC @ {:.0} JPY", lot, exec_price);
                    } else {
                        self.state = PositionState::Short {
                            entry_price: exec_price,
                            entry_time: curr_bar.timestamp,
                            size: lot,
                        };
                        println!("  >>> [ENTRY SHORT] {:.3} BTC @ {:.0} JPY", lot, exec_price);
                    }
                }
            }
        }

        Ok(())
    }

    fn check_take_profit_long(
        &self,
        prev2: &SpreadMomentum,
        prev1: &SpreadMomentum,
        curr: &SpreadMomentum,
    ) -> bool {
        curr.momentum > self.params.take_profit_threshold
            && prev2.momentum > prev1.momentum
            && prev1.momentum > curr.momentum
    }

    fn check_take_profit_short(
        &self,
        prev2: &SpreadMomentum,
        prev1: &SpreadMomentum,
        curr: &SpreadMomentum,
    ) -> bool {
        curr.momentum < -self.params.take_profit_threshold
            && prev2.momentum < prev1.momentum
            && prev1.momentum < curr.momentum
    }

    async fn execute_order(
        &self,
        client: &BitflyerClient,
        side: &str,
        size: f64,
        fallback_price: f64,
    ) -> Result<f64> {
        if self.live_cfg.dry_run {
            let slip = self.params.slippage_rate;
            let fill_price = if side == "BUY" {
                fallback_price * (1.0 + slip)
            } else {
                fallback_price * (1.0 - slip)
            };
            println!(
                "  [DRY-RUN ORDER] {} {:.3} BTC @ {:.1} JPY (slippage {:.3}%)",
                side,
                size,
                fill_price,
                slip * 100.0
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
        is_long: bool,
        entry_time: DateTime<Utc>,
        entry_price: f64,
        exit_time: DateTime<Utc>,
        exit_price: f64,
        size: f64,
        reason: &str,
    ) {
        let gross_pnl = if is_long {
            (exit_price - entry_price) * size
        } else {
            (entry_price - exit_price) * size
        };
        let fee = (entry_price + exit_price) * size * self.params.fee_rate;
        let net_pnl = gross_pnl - fee;

        self.daily_pnl += net_pnl;
        self.total_pnl += net_pnl;
        self.trade_count += 1;
        if net_pnl > 0.0 {
            self.win_count += 1;
        }

        let side_label = if is_long { "LONG" } else { "SHORT" };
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

        let is_new_file =
            !path.exists() || fs::metadata(path).map(|m| m.len() == 0).unwrap_or(true);
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;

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
        match &self.state {
            PositionState::Flat => "FLAT".to_string(),
            PositionState::Long { entry_price, .. } => format!("LONG@{:.0}", entry_price),
            PositionState::Short { entry_price, .. } => format!("SHORT@{:.0}", entry_price),
        }
    }
}
