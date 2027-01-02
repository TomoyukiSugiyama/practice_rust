use anyhow::{anyhow, Context, Result};
use chrono::NaiveDateTime;
use serde::Deserialize;
use std::{collections::HashMap, fs::File, path::Path};

use crate::config::AccountConfig;

pub const DEFAULT_REPORT_CSV: &str = "outputs/live_trades.csv";

#[derive(Debug, Deserialize)]
struct LiveTradeRow {
    mode: String,
    #[allow(dead_code)]
    product_code: String,
    #[allow(dead_code)]
    side: String,
    entry_time_jst: String,
    #[allow(dead_code)]
    entry_price: f64,
    exit_time_jst: String,
    #[allow(dead_code)]
    exit_price: f64,
    #[allow(dead_code)]
    size: f64,
    gross_pnl: f64,
    fee: f64,
    net_pnl: f64,
    #[allow(dead_code)]
    cumulative_pnl: f64,
    exit_reason: String,
}

pub fn run_live_report(csv_path: &str, mode_filter: Option<&str>) -> Result<()> {
    let path = Path::new(csv_path);
    if !path.exists() {
        return Err(anyhow!(
            "トレード履歴ファイルが見つかりません: {}（まだ決済が1回も発生していないか、パスが異なります）",
            csv_path
        ));
    }

    let file = File::open(path).with_context(|| format!("CSVオープンエラー: {}", csv_path))?;
    let mut rdr = csv::Reader::from_reader(file);

    let mut rows: Vec<LiveTradeRow> = Vec::new();
    for result in rdr.deserialize() {
        let row: LiveTradeRow = result.context("CSV行のパースに失敗しました")?;
        if let Some(target_mode) = mode_filter {
            if row.mode.eq_ignore_ascii_case(target_mode) {
                rows.push(row);
            }
        } else {
            rows.push(row);
        }
    }

    if rows.is_empty() {
        println!(
            "対象となるトレード記録が 0 件です (file: {}, filter: {:?})",
            csv_path, mode_filter
        );
        return Ok(());
    }

    let account = AccountConfig::default();
    let n = rows.len() as f64;
    let total_pnl: f64 = rows.iter().map(|r| r.net_pnl).sum();
    let total_gross: f64 = rows.iter().map(|r| r.gross_pnl).sum();
    let total_fee: f64 = rows.iter().map(|r| r.fee).sum();

    let wins: Vec<f64> = rows
        .iter()
        .filter(|r| r.net_pnl > 0.0)
        .map(|r| r.net_pnl)
        .collect();
    let losses: Vec<f64> = rows
        .iter()
        .filter(|r| r.net_pnl <= 0.0)
        .map(|r| r.net_pnl)
        .collect();

    let win_rate = (wins.len() as f64 / n) * 100.0;
    let avg_win = if wins.is_empty() {
        0.0
    } else {
        wins.iter().sum::<f64>() / wins.len() as f64
    };
    let avg_loss = if losses.is_empty() {
        0.0
    } else {
        losses.iter().sum::<f64>() / losses.len() as f64
    };
    let payoff_ratio = if avg_loss.abs() > 1e-9 {
        avg_win / avg_loss.abs()
    } else {
        f64::INFINITY
    };

    // 実測の最大ドローダウン
    let mut peak = 0.0_f64;
    let mut cum = 0.0_f64;
    let mut actual_max_dd = 0.0_f64;
    for r in &rows {
        cum += r.net_pnl;
        if cum > peak {
            peak = cum;
        }
        let dd = peak - cum;
        if dd > actual_max_dd {
            actual_max_dd = dd;
        }
    }

    // 期待値 e と 標準偏差 σ
    let e = total_pnl / n;
    let variance = if rows.len() > 1 {
        rows.iter()
            .map(|r| (r.net_pnl - e).powi(2))
            .sum::<f64>()
            / (n - 1.0)
    } else {
        0.0
    };
    let sigma = variance.sqrt();
    let sr_per_trade = if sigma > 1e-9 { e / sigma } else { 0.0 };

    // 稼働期間から年率トレード数 N_annual を推定
    let first_dt = NaiveDateTime::parse_from_str(&rows.first().unwrap().entry_time_jst, "%Y-%m-%d %H:%M:%S")
        .unwrap_or_default();
    let last_dt = NaiveDateTime::parse_from_str(&rows.last().unwrap().exit_time_jst, "%Y-%m-%d %H:%M:%S")
        .unwrap_or_default();
    let elapsed_hours = ((last_dt - first_dt).num_minutes().max(5) as f64) / 60.0;
    let elapsed_days = elapsed_hours / 24.0;
    let est_annual_trades = (n / elapsed_days) * 365.0;

    // 運用要件スコア (4/9 * N_annual * SR^2) と -3σ最大DD
    let req_score = if sr_per_trade > 0.0 {
        (4.0 / 9.0) * est_annual_trades * sr_per_trade.powi(2)
    } else {
        0.0
    };

    let (theo_max_dd_3sigma, n_guarantee) = if e > 0.0 && sigma > 0.0 {
        let dd = (9.0 / 4.0) * (sigma.powi(2) / e);
        let ng = 9.0 * (sigma / e).powi(2);
        (dd, ng)
    } else {
        (f64::INFINITY, f64::INFINITY)
    };

    // 決済理由別カウント
    let mut reason_counts: HashMap<String, usize> = HashMap::new();
    for r in &rows {
        *reason_counts.entry(r.exit_reason.clone()).or_insert(0) += 1;
    }

    // バックテスト基準値
    let bt_expected_pnl = 3.68;
    let bt_win_rate = 57.83;
    let bt_sigma = 52.10;

    println!("============================================================");
    println!("             TRADE BOT FORWARD TEST REPORT                  ");
    println!("============================================================");
    println!("Source File     : {}", csv_path);
    println!(
        "Period (JST)    : {} -> {} ({:.1} 時間 / {:.2} 日)",
        rows.first().unwrap().entry_time_jst,
        rows.last().unwrap().exit_time_jst,
        elapsed_hours,
        elapsed_days
    );
    println!("Total Trades    : {} 回 (推定年率: {:.0} 回/年)", rows.len(), est_annual_trades);
    println!(
        "Win Rate        : {:.2}% ({}勝 / {}敗)  [BT基準: {:.2}%]",
        win_rate,
        wins.len(),
        losses.len(),
        bt_win_rate
    );
    println!(
        "Total Net PnL   : {:+.2} JPY (粗利: {:+.2} / 手数料: {:.2})",
        total_pnl, total_gross, total_fee
    );
    println!(
        "Avg Win / Loss  : {:+.2} JPY / {:+.2} JPY (Payoff Ratio: {:.2})",
        avg_win, avg_loss, payoff_ratio
    );
    println!(
        "Actual Max DD   : {:.2} JPY ({:.2}% of {:.0} JPY)",
        actual_max_dd,
        (actual_max_dd / account.initial_capital) * 100.0,
        account.initial_capital
    );
    println!("Exit Reasons    : {:?}", reason_counts);
    println!("------------------------------------------------------------");
    println!("        ストラテジー統計評価 (フォワード実測 vs バックテスト)     ");
    println!("------------------------------------------------------------");
    println!(
        "期待値 e (1回)  : {:+.2} JPY   [BT基準: {:+.2} JPY | 乖離: {:+.2} JPY]",
        e,
        bt_expected_pnl,
        e - bt_expected_pnl
    );
    println!(
        "標準偏差 σ      : {:.2} JPY    [BT基準: {:.2} JPY]",
        sigma, bt_sigma
    );
    println!("1回あたり SR    : {:+.4}       [BT基準: +0.0706]", sr_per_trade);

    if req_score.is_finite() && req_score > 0.0 {
        println!(
            "運用要件スコア  : {:.2}         [目標 A >= 3.00 | BT基準: 4.96]",
            req_score
        );
    } else {
        println!("運用要件スコア  : N/A (期待値 e <= 0 のため算出不可)");
    }

    if theo_max_dd_3sigma.is_finite() {
        println!(
            "-3σ 最大DD推定  : {:.0} JPY ({:.1}% of 初期資金) [許容上限: 2,000 JPY (10%)]",
            theo_max_dd_3sigma,
            (theo_max_dd_3sigma / account.initial_capital) * 100.0
        );
        println!(
            "99.7%元本保証 N : {:.0} 回      [BT基準: 1,805 回]",
            n_guarantee
        );
    } else {
        println!("-3σ 最大DD推定  : 算出不可 (期待値 e <= 0)");
    }
    println!("------------------------------------------------------------");

    if rows.len() < 30 {
        println!(
            "💡 判定 [サンプル蓄積中: {}/30回]: 試行回数が少ないため標準偏差(±{:.1}円)のブレが大きい段階です。まずは30〜50トレードまで継続してください。",
            rows.len(),
            sigma
        );
    } else if e > 0.0 && req_score >= 3.0 && theo_max_dd_3sigma <= account.initial_capital * 0.10 {
        println!("✅ 判定 [合格・本番移行可能]: 実相場でも期待値プラスかつ運用要件(Score>=3.0, -3σDD<=10%)を満たしています！");
    } else if e > 0.0 {
        println!("⚠️ 判定 [プラス圏だが要観察]: 期待値はプラスですが、バックテスト基準より収益性が低いかDDが大きめです。もう数日データを集めて確認してください。");
    } else {
        println!("🛑 判定 [要見直し]: 30回以上の試行で期待値 e がマイナスです。実相場のスプレッド・スリッページ影響を点検してください。");
    }
    println!("============================================================");

    Ok(())
}
