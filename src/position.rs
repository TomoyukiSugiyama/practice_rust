use chrono::{DateTime, Utc};

use crate::config::StrategyParams;

pub enum PositionSide {
    Long,
    Short,
}

pub enum PositionState {
    Flat,
    Long {
        entry_price: f64,
        entry_time: DateTime<Utc>,
    },
    Short {
        entry_price: f64,
        entry_time: DateTime<Utc>,
    },
}

#[derive(Debug)]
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
        }
    }

    pub fn print_report(&self, params: &StrategyParams) {
        println!("========================================");
        println!("            Strategy Params             ");
        println!("========================================");
        println!("EMA Short Period      : {}", params.ema_short_period);
        println!("EMA Long Period       : {}", params.ema_long_period);
        println!("ATR Period            : {}", params.atr_period);
        println!("Smooth Period         : {}", params.smooth_period);
        println!("Entry Threshold       : {:.5}", params.entry_threshold);
        println!("Min ATR               : {:.3} %", params.min_atr_pct * 100.0);
        println!("Take Profit Threshold : {:.5}", params.take_profit_threshold);
        println!("Stop Loss             : {:.2} %", params.stop_loss_pct * 100.0);
        println!("Cooldown Bars         : {}", params.cooldown_bars);
        println!("Fee Rate              : {:.3} %", params.fee_rate * 100.0);
        println!("Slippage Rate         : {:.3} %", params.slippage_rate * 100.0);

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
            "#{:02} [{}] {} ({:.4}) -> {} ({:.4}) | PnL: {:+.5} [{:?}]",
            i + 1,
            side_str,
            t.entry_time.format("%H:%M"),
            t.entry_price,
            t.exit_time.format("%H:%M"),
            t.exit_price,
            t.net_pnl,
            t.exit_reason
        );
    }
}
