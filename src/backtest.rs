use std::error::Error;

use crate::{
    config::{AccountConfig, StrategyParams},
    indicator, plot,
    position::{BacktestSummary, print_trade_history},
    signal, stock, strategy,
};

pub fn run_sensitivity(bars_5m: &[stock::Bar], base: &StrategyParams) {
    let momentum = indicator::ema_spread_momentum(bars_5m, base);

    let elapsed_days = if bars_5m.len() >= 2 {
        let secs = (bars_5m.last().unwrap().timestamp - bars_5m.first().unwrap().timestamp)
            .num_seconds()
            .max(300) as f64;
        secs / 86400.0
    } else {
        365.0
    };

    let thresholds = [0.06, 0.07, 0.08, 0.09, 0.10];
    let stop_losses = [0.005, 0.010, 0.015, 0.020];
    let cooldowns = [8, 16, 24];

    println!(
        "Thresh | SL(%) | CD | Trades | WinRate |  NetPnL  |   PF  |  MaxDD  | Exp(e) | Std(σ) |   SR   | ReqScr |  -3σDD"
    );
    println!(
        "-----------------------------------------------------------------------------------------------------------------"
    );

    for &th in &thresholds {
        for &sl in &stop_losses {
            for &cd in &cooldowns {
                let params = StrategyParams {
                    entry_threshold: th,
                    take_profit_threshold: th * 0.75,
                    stop_loss_pct: sl,
                    cooldown_bars: cd,
                    ..*base
                };
                let account = AccountConfig::default();

                let signals = signal::detect_signals(bars_5m, &momentum, &params);
                let trades =
                    strategy::run_strategy(bars_5m, &momentum, &signals, &params, &account);
                let summary = BacktestSummary::from_trades(&trades);

                let n = trades.len() as f64;
                let (e, sigma, sr, req_score, theo_dd_3s) = if trades.len() > 1 {
                    let mean = summary.total_net_pnl / n;
                    let var = trades
                        .iter()
                        .map(|t| (t.net_pnl - mean).powi(2))
                        .sum::<f64>()
                        / (n - 1.0);
                    let std_dev = var.sqrt();
                    let sharpe = if std_dev > 1e-9 { mean / std_dev } else { 0.0 };
                    let annual_n = (n / elapsed_days) * 365.0;

                    if mean > 0.0 && std_dev > 1e-9 {
                        let score = (4.0 / 9.0) * annual_n * sharpe.powi(2);
                        let dd_3s = (9.0 / 4.0) * (std_dev.powi(2) / mean);
                        (mean, std_dev, sharpe, score, dd_3s)
                    } else {
                        (mean, std_dev, sharpe, 0.0, f64::INFINITY)
                    }
                } else {
                    (0.0, 0.0, 0.0, 0.0, f64::INFINITY)
                };

                let dd_3s_str = if theo_dd_3s.is_finite() {
                    format!("{:>7.1}", theo_dd_3s)
                } else {
                    "    N/A".to_string()
                };

                println!(
                    "{:>6.2} | {:>5.1} | {:>2} | {:>6} | {:>6.2}% | {:>+8.4} | {:>5.2} | {:>7.4} | {:>+6.2} | {:>6.2} | {:>+6.4} | {:>6.2} | {}",
                    th,
                    sl * 100.0,
                    cd,
                    summary.total_trades,
                    summary.win_rate,
                    summary.total_net_pnl,
                    summary.profit_factor,
                    summary.max_drawdown,
                    e,
                    sigma,
                    sr,
                    req_score,
                    dd_3s_str
                );
            }
        }
    }
}

pub fn run_single(
    bars_5m: &[stock::Bar],
    params: &StrategyParams,
    account: &AccountConfig,
    chart_path: &str,
) -> Result<(), Box<dyn Error>> {
    let momentum = indicator::ema_spread_momentum(bars_5m, params);
    let signals = signal::detect_signals(bars_5m, &momentum, params);
    let trades = strategy::run_strategy(bars_5m, &momentum, &signals, params, account);

    let summary = BacktestSummary::from_trades(&trades);
    summary.print_report(params, account);
    print_trade_history(&trades);

    plot::export(chart_path, bars_5m, &momentum, &trades, params)?;
    Ok(())
}
