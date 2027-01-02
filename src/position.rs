use chrono::{DateTime, Utc};

use crate::config::{AccountConfig, StrategyParams};

#[derive(Debug,Clone)]
pub enum PositionSide {
    Long,
    Short,
}

pub enum PositionState {
    Flat,
    Long {
        entry_price: f64,
        entry_time: DateTime<Utc>,
        size: f64,
    },
    Short {
        entry_price: f64,
        entry_time: DateTime<Utc>,
        size: f64,
    },
}

#[derive(Debug, Clone)]
pub enum ExitReason {
    StopLoss,
    MomentumExit,
}

pub struct TradeRecord {
    pub side: PositionSide,
    pub entry_time: DateTime<Utc>,
    pub entry_price: f64,
    pub exit_time: DateTime<Utc>,
    pub exit_price: f64,
    pub size: f64,
    pub net_pnl: f64,
    pub gross_pnl: f64,
    pub cost: f64,
    pub exit_reason: ExitReason,
}

pub struct BacktestSummary {
    pub total_trades: usize,
    pub long_trades: usize,
    pub short_trades: usize,
    pub wins: usize,
    pub losses: usize,
    pub win_rate: f64,
    pub total_net_pnl: f64,
    pub total_gross_pnl: f64,
    pub total_fee: f64,
    pub gross_profit: f64,
    pub gross_loss: f64,
    pub profit_factor: f64,
    pub avg_win: f64,
    pub avg_loss: f64,
    pub risk_reward_ratio: f64,
    pub max_drawdown: f64,
    pub duration_days: f64,
    pub expected_pnl_per_trade: f64, // e: 1トレード期待値 (JPY)
    pub std_dev_per_trade: f64,      // σ: 1トレード損益の標準偏差 (JPY)
    pub trade_sharpe_ratio: f64,     // SR: e / σ
    pub annualized_trades: f64,      // N: 年間換算トレード数
    pub requirement_score: f64,      // 4/9 * N * (e/σ)^2
    pub theoretical_max_dd: f64,     // D = 9/4 * σ^2 / e (-3σ想定最大DD)
    pub guarantee_trades: f64,       // n_guarantee = 9 * (σ/e)^2 (99.7%元本保証回数)
}

impl BacktestSummary {
    pub fn from_trades(trades: &[TradeRecord]) -> Self {
        let total_trades = trades.len();
        let mut long_trades = 0;
        let mut short_trades = 0;
        let mut wins = 0;
        let mut losses = 0;
        let mut gross_profit = 0.0;
        let mut gross_loss = 0.0;

        let mut cumulative_pnl = 0.0;
        let mut peak_pnl = 0.0;
        let mut max_drawdown = 0.0;

        let mut total_gross_pnl = 0.0;
        let mut total_fee = 0.0;

        for t in trades {
            total_gross_pnl += t.gross_pnl;
            total_fee += t.cost;

            match t.side {
                PositionSide::Long => long_trades += 1,
                PositionSide::Short => short_trades += 1,
            }

            if t.net_pnl > 0.0 {
                wins += 1;
                gross_profit += t.net_pnl;
            } else {
                losses += 1;
                gross_loss += t.net_pnl.abs();
            }

            cumulative_pnl += t.net_pnl;
            if cumulative_pnl > peak_pnl {
                peak_pnl = cumulative_pnl;
            }
            let dd = peak_pnl - cumulative_pnl;
            if dd > max_drawdown {
                max_drawdown = dd;
            }
        }

        let duration_days = match (trades.first(), trades.last()) {
            (Some(first), Some(last)) => {
                let secs = (last.exit_time - first.entry_time).num_seconds().max(1) as f64;
                secs / 86400.0
            }
            _ => 1.0,
        };

        let total_net_pnl = gross_profit - gross_loss;
        let win_rate = if total_trades > 0 {
            (wins as f64 / total_trades as f64) * 100.0
        } else {
            0.0
        };

        let profit_factor = if gross_loss > 0.0 {
            gross_profit / gross_loss
        } else if gross_profit > 0.0 {
            f64::INFINITY
        } else {
            0.0
        };

        let avg_win = if wins > 0 {
            gross_profit / wins as f64
        } else {
            0.0
        };
        let avg_loss = if losses > 0 {
            gross_loss / losses as f64
        } else {
            0.0
        };
        let risk_reward_ratio = if avg_loss > 0.0 {
            avg_win / avg_loss
        } else {
            0.0
        };

        let expected_pnl_per_trade = if total_trades > 0 {
            total_net_pnl / total_trades as f64
        } else {
            0.0
        };

        let std_dev_per_trade = if total_trades > 0 {
            let variance = trades
                .iter()
                .map(|t| (t.net_pnl - expected_pnl_per_trade).powi(2))
                .sum::<f64>()
                / total_trades as f64;
            variance.sqrt()
        } else {
            0.0
        };

        let trade_sharpe_ratio = if std_dev_per_trade > 0.0 {
            expected_pnl_per_trade / std_dev_per_trade
        } else {
            0.0
        };

        let annualized_trades = total_trades as f64 * (365.0 / duration_days);

        let requirement_score = if expected_pnl_per_trade > 0.0 && std_dev_per_trade > 0.0 {
            (4.0 / 9.0) * annualized_trades * trade_sharpe_ratio.powi(2)
        } else if expected_pnl_per_trade < 0.0 && std_dev_per_trade > 0.0 {
            -(4.0 / 9.0) * annualized_trades * trade_sharpe_ratio.powi(2)
        } else {
            0.0
        };

        let theoretical_max_dd = if expected_pnl_per_trade > 0.0 {
            (9.0 / 4.0) * std_dev_per_trade.powi(2) / expected_pnl_per_trade
        } else {
            f64::INFINITY
        };

        let guarantee_trades = if expected_pnl_per_trade > 0.0 {
            9.0 * (std_dev_per_trade / expected_pnl_per_trade).powi(2)
        } else {
            f64::INFINITY
        };

        Self {
            total_trades,
            long_trades,
            short_trades,
            wins,
            losses,
            win_rate,
            total_net_pnl,
            total_gross_pnl,
            total_fee,
            gross_profit,
            gross_loss,
            profit_factor,
            avg_win,
            avg_loss,
            risk_reward_ratio,
            max_drawdown,
            duration_days,
            expected_pnl_per_trade,
            std_dev_per_trade,
            trade_sharpe_ratio,
            annualized_trades,
            requirement_score,
            theoretical_max_dd,
            guarantee_trades,
        }
    }

    pub fn print_report(&self, params: &StrategyParams, account: &AccountConfig) {
        let net_roi_pct = (self.total_net_pnl / account.initial_capital) * 100.0;
        let annualized_roi_pct = net_roi_pct * (365.0 / self.duration_days);
        let target_roi_pct = account.target_anual_roi * 100.0;
        let max_dd_pct = (self.max_drawdown.abs() / account.initial_capital) * 100.0;
        let limit_dd_pct = account.max_dd_limit_pct * 100.0;
        let target_ratio_a = if account.max_dd_limit_pct > 0.0 {
            account.target_anual_roi / account.max_dd_limit_pct
        } else {
            0.0
        };
        let theo_dd_pct = if self.theoretical_max_dd.is_finite() {
            (self.theoretical_max_dd / account.initial_capital) * 100.0
        } else {
            f64::INFINITY
        };

        println!("========================================");
        println!("       ACCOUNT & RISK EVALUATION        ");
        println!("========================================");
        println!("Initial Capital  : {:.0} JPY", account.initial_capital);
        println!(
            "Risk / Trade     : {:.2} %",
            account.risk_per_trade_pct * 100.0
        );
        println!(
            "Lot Range        : {:.3} - {:.3} BTC",
            account.min_lot, account.max_lot
        );
        println!(
            "Final Equity     : {:.0} JPY ({:+.2} %)",
            account.initial_capital + self.total_net_pnl,
            net_roi_pct
        );
        println!(
            "Annualized ROI   : {:+.2} % (Target: {:.1} %)",
            annualized_roi_pct, target_roi_pct
        );
        println!(
            "Max Drawdown     : {:.0} JPY ({:.2} % / Limit: {:.1} %)",
            self.max_drawdown, max_dd_pct, limit_dd_pct
        );

        if max_dd_pct > limit_dd_pct {
            println!(
                "Risk Status      : [NG] 許容DD上限({:.1}%)を超過！risk_per_trade_pct を下げてください",
                limit_dd_pct
            );
        } else if max_dd_pct > limit_dd_pct * 0.6 {
            println!(
                "Risk Status      : [CAUTION] 実運用では過去DDの1.5倍が起き得るため余裕を見てください"
            );
        } else {
            println!("Risk Status      : [OK] 許容DD内に収まっています");
        }
        if annualized_roi_pct >= target_roi_pct {
            println!(
                "ROI Status       : [OK] 目標年利({:.1}%)を達成しています",
                target_roi_pct
            );
        } else {
            println!(
                "ROI Status       : [NG] 目標年利({:.1}%)に未達です",
                target_roi_pct
            );
        }
        println!("========================================");
        println!("    STATISTICAL STRATEGY REQUIREMENT    ");
        println!("========================================");
        println!(
            "Expected PnL (e) : {:+.2} JPY / trade",
            self.expected_pnl_per_trade
        );
        println!(
            "Std Dev (σ)      : {:.2} JPY / trade",
            self.std_dev_per_trade
        );
        println!("Trade SR (e/σ)   : {:.4}", self.trade_sharpe_ratio);
        println!(
            "Annual Trades (N): {:.0} trades/yr ({:.1} days)",
            self.annualized_trades, self.duration_days
        );
        println!(
            "Requirement Score: {:.2} (Target Ratio A: {:.2})",
            self.requirement_score, target_ratio_a
        );
        if self.theoretical_max_dd.is_finite() {
            println!(
                "-3σ Max DD (D)   : {:.0} JPY ({:.2} % / Limit: {:.1} %)",
                self.theoretical_max_dd, theo_dd_pct, limit_dd_pct
            );
        } else {
            println!("-3σ Max DD (D)   : N/A (期待値 e <= 0)");
        }
        if self.guarantee_trades.is_finite() {
            let guarantee_days = if self.annualized_trades > 0.0 {
                self.guarantee_trades / (self.annualized_trades / 365.0)
            } else {
                0.0
            };
            println!(
                "99.7% Guarantee  : {:.0} trades (約 {:.0} 日)",
                self.guarantee_trades, guarantee_days
            );
        } else {
            println!("99.7% Guarantee  : N/A (期待値 e <= 0)");
        }

        if self.requirement_score >= target_ratio_a && theo_dd_pct <= limit_dd_pct {
            println!("Stat Status      : [OK] 数理要件・-3σ想定DDともに目標をクリアしています");
        } else if self.requirement_score >= target_ratio_a {
            println!(
                "Stat Status      : [CAUTION] 運用レシオは達成していますが、-3σ想定DD({:.1}%)が許容DD({:.1}%)を超過（資金増額またはロット縮小を推奨）",
                theo_dd_pct, limit_dd_pct
            );
        } else {
            println!(
                "Stat Status      : [NG] 運用レシオ(目標 {:.2})に未達です（期待値e・勝率・トレード数Nの改善が必要）",
                target_ratio_a
            );
        }

        println!("========================================");
        println!("            Strategy Params             ");
        println!("========================================");
        println!("EMA Short Period      : {}", params.ema_short_period);
        println!("EMA Long Period       : {}", params.ema_long_period);
        println!("ATR Period            : {}", params.atr_period);
        println!("Smooth Period         : {}", params.smooth_period);
        println!(
            "Entry Threshold       : {:.5} (Mx: {:.5})",
            params.entry_threshold, params.max_entry_threshold
        );
        println!(
            "Min ATR               : {:.3} %",
            params.min_atr_pct * 100.0
        );
        println!(
            "Take Profit Threshold : {:.5}",
            params.take_profit_threshold
        );
        println!(
            "Stop Loss             : {:.2} %",
            params.stop_loss_pct * 100.0
        );
        println!("Cooldown Bars         : {}", params.cooldown_bars);
        println!("Fee Rate              : {:.3} %", params.fee_rate * 100.0);
        println!(
            "Slippage Rate         : {:.3} %",
            params.slippage_rate * 100.0
        );

        println!("========================================");
        println!("        BACKTEST SUMMARY REPORT         ");
        println!("========================================");
        println!(
            "Total Trades     : {} (Long: {}, Short: {})",
            self.total_trades, self.long_trades, self.short_trades
        );
        println!("Wins / Losses    : {} W / {} L", self.wins, self.losses);
        println!("Win Rate         : {:.2} %", self.win_rate);
        println!("----------------------------------------");
        println!("Total Net PnL    : {:+.5}", self.total_net_pnl);
        println!("  (Gross PnL)    : {:+.5}", self.total_gross_pnl);
        println!("  (Total Fee)    : -{:.5}", self.total_fee);
        println!("Gross Profit     : +{:.5}", self.gross_profit);
        println!("Gross Loss       : -{:.5}", self.gross_loss);
        println!("Profit Factor    : {:.2}", self.profit_factor);
        println!("----------------------------------------");
        println!("Avg Win          : +{:.5}", self.avg_win);
        println!("Avg Loss         : -{:.5}", self.avg_loss);
        println!("Risk/Reward      : {:.2}", self.risk_reward_ratio);
        println!("Max Drawdown     : -{:.5}", self.max_drawdown);
        println!("========================================");
    }
}

pub fn print_trade_history(trades: &[TradeRecord]) {
    println!("\n--- Trade History ---");
    for (i, t) in trades.iter().enumerate() {
        let side_str = match t.side {
            PositionSide::Long => "LONG ",
            PositionSide::Short => "SHORT",
        };
        println!(
            "#{:02} [{} {:.3}] {} ({:.4}) -> {} ({:.4}) | PnL: {:+.5} [{:?}]",
            i + 1,
            side_str,
            t.size,
            t.entry_time.format("%H:%M"),
            t.entry_price,
            t.exit_time.format("%H:%M"),
            t.exit_price,
            t.net_pnl,
            t.exit_reason
        );
    }
}
