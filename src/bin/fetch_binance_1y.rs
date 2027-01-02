use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufRead, BufReader, Cursor, Write},
    path::Path,
};
use zip::ZipArchive;

/// 既存の stock.rs の CSV パーサーに合わせて切り替えてください
/// true  -> "2026-01-01T00:00:00Z" (ISO8601文字列)
/// false -> "1767225600" (UNIXタイムスタンプ秒)
const FORMAT_TIMESTAMP_AS_ISO: bool = false;

/// USDT建て価格を bitFlyer FX_BTC_JPY スケールに合わせるための換算レート
const USD_TO_JPY_RATE: f64 = 150.0;

const OUTPUT_CSV_PATH: &str = "data/btcusdt_1m_1y.csv";

#[derive(Debug, Clone)]
struct Candle1m {
    ts_sec: i64,
    open: f64,
    high: f64,
    low: f64,
    close: f64,
    volume: f64,
}

#[tokio::main]
async fn main() -> Result<()> {
    let target_months: Vec<(i32, u32)> = (1..=12).map(|m| (2026, m)).collect();

    println!("====================================================");
    println!("  Binance Vision BTCUSDT 1m 1年分データセット生成");
    println!("====================================================");
    println!("対象期間    : 2026-01 〜 2026-12 ({} ヶ月)", target_months.len());
    println!("円換算レート: 1 USDT = {:.1} JPY", USD_TO_JPY_RATE);
    println!("出力先      : {}", OUTPUT_CSV_PATH);
    println!("====================================================\n");

    let client = reqwest::Client::builder()
        .user_agent("trade-bot-dataset-fetcher/1.0")
        .build()?;

    let mut candles: BTreeMap<i64, Candle1m> = BTreeMap::new();

    for (year, month) in target_months {
        let base = "https://data.binance.vision";
        let prefix = "data/futures/um/monthly/klines/BTCUSDT/1m";
        let filename = format!("BTCUSDT-1m-{:04}-{:02}.zip", year, month);
        let url = format!("{}/{}/{}", base, prefix, filename);

        print!("[Fetch] {} をダウンロード中... ", filename);
        std::io::stdout().flush()?;

        let resp = client
            .get(&url)
            .send()
            .await
            .with_context(|| format!("HTTPリクエスト失敗: {}", url))?;

        if !resp.status().is_success() {
            println!("スキップ (HTTP {})", resp.status());
            continue;
        }

        let bytes = resp.bytes().await?;
        let cursor = Cursor::new(bytes);
        let mut archive = ZipArchive::new(cursor)
            .with_context(|| format!("ZIP解凍失敗: {}", filename))?;

        let mut month_count = 0usize;
        for i in 0..archive.len() {
            let file = archive.by_index(i)?;
            if !file.name()?.ends_with(".csv") {
                continue;
            }

            let reader = BufReader::new(file);
            for line_res in reader.lines() {
                let line = line_res?;
                let cols: Vec<&str> = line.split(',').collect();
                if cols.len() < 6 {
                    continue;
                }

                let Ok(open_time_ms) = cols[0].trim().parse::<i64>() else {
                    continue;
                };
                let Ok(open) = cols[1].trim().parse::<f64>() else {
                    continue;
                };
                let Ok(high) = cols[2].trim().parse::<f64>() else {
                    continue;
                };
                let Ok(low) = cols[3].trim().parse::<f64>() else {
                    continue;
                };
                let Ok(close) = cols[4].trim().parse::<f64>() else {
                    continue;
                };
                let Ok(volume) = cols[5].trim().parse::<f64>() else {
                    continue;
                };

                let ts_sec = open_time_ms / 1000;
                candles.insert(
                    ts_sec,
                    Candle1m {
                        ts_sec,
                        open: open * USD_TO_JPY_RATE,
                        high: high * USD_TO_JPY_RATE,
                        low: low * USD_TO_JPY_RATE,
                        close: close * USD_TO_JPY_RATE,
                        volume,
                    },
                );
                month_count += 1;
            }
        }

        println!("完了 ({} 本 | 累計 {} 本)", month_count, candles.len());
    }

    if candles.is_empty() {
        anyhow::bail!("有効なローソク足データが1件も取得できませんでした。");
    }

    let out_path = Path::new(OUTPUT_CSV_PATH);
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut out_file = File::create(out_path)?;
    writeln!(out_file, "timestamp,open,high,low,close,volume")?;

    for c in candles.values() {
        let ts_str = if FORMAT_TIMESTAMP_AS_ISO {
            DateTime::<Utc>::from_timestamp(c.ts_sec, 0)
                .unwrap()
                .to_rfc3339()
        } else {
            c.ts_sec.to_string()
        };

        writeln!(
            out_file,
            "{},{:.2},{:.2},{:.2},{:.2},{:.6}",
            ts_str, c.open, c.high, c.low, c.close, c.volume
        )?;
    }

    let first_ts = DateTime::<Utc>::from_timestamp(*candles.keys().next().unwrap(), 0).unwrap();
    let last_ts = DateTime::<Utc>::from_timestamp(*candles.keys().last().unwrap(), 0).unwrap();

    println!("\n====================================================");
    println!("  データセット生成完了！");
    println!("====================================================");
    println!("総データ数 : {} 本 (1分足)", candles.len());
    println!("開始日時   : {}", first_ts.to_rfc3339());
    println!("終了日時   : {}", last_ts.to_rfc3339());
    println!("保存先     : {}", OUTPUT_CSV_PATH);
    println!("====================================================");

    Ok(())
}
