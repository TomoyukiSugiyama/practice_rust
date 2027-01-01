use std::error::Error;

use crate::{
    config::{AccountConfig, StrategyParams},
    indicator, plot,
    position::{BacktestSummary, print_trade_history},
    signal, stock, strategy,
};

pub fn run_sensitivity(bars_5m: &[stock::Bar], base: &StrategyParams) {
    let momentum = indicator::ema_spread_momentum(bars_5m, base);

    let thresholds = [0.06, 0.07, 0.08, 0.09, 0.10];
    let stop_losses = [0.005, 0.010, 0.015, 0.020];
    let cooldowns = [8, 16, 24];

    println!("Thresh | SL(%) | CD | Trades | WinRate |  NetPnL  |   PF  |  MaxDD");
    println!("---------------------------------------------------------------------");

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

                println!(
                    "{:>6.2} | {:>5.1} | {:>2} | {:>6} | {:>6.2}% | {:>+8.4} | {:>5.2} | {:>7.4}",
                    th,
                    sl * 100.0,
                    cd,
                    summary.total_trades,
                    summary.win_rate,
                    summary.total_net_pnl,
                    summary.profit_factor,
                    summary.max_drawdown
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
