use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Duration, NaiveDateTime, Timelike, Utc};
use std::collections::{BTreeMap, VecDeque};
use tokio::time::sleep;

use crate::{
    live::client::{BitflyerClient, PublicExecution},
    stock::Bar,
};

pub fn floor_to_5m(dt: DateTime<Utc>) -> DateTime<Utc> {
    let minute = (dt.minute() / 5) * 5;
    dt.with_minute(minute)
        .and_then(|d| d.with_second(0))
        .and_then(|d| d.with_nanosecond(0))
        .unwrap_or(dt)
}

fn parse_exec_date(s: &str) -> Result<DateTime<Utc>> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Ok(dt.with_timezone(&Utc));
    }

    for fmt in &[
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
    ] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(s, fmt) {
            return Ok(DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc));
        }
    }

    Err(anyhow!("exec_date のパースに失敗しました: {}", s))
}

#[derive(Debug, Clone)]
struct BuildingBar {
    timestamp: DateTime<Utc>,
    open: f64,
    high: f64,
    low: f64,
    close: f64,
    volume: f64,
}

impl BuildingBar {
    fn new(timestamp: DateTime<Utc>, price: f64, size: f64) -> Self {
        Self {
            timestamp,
            open: price,
            high: price,
            low: price,
            close: price,
            volume: size,
        }
    }

    fn update(&mut self, price: f64, size: f64) {
        if price > self.high {
            self.high = price;
        }
        if price < self.low {
            self.low = price;
        }
        self.close = price;
        self.volume += size;
    }

    fn into_bar(self) -> Bar {
        Bar {
            timestamp: self.timestamp,
            open: self.open,
            high: self.high,
            low: self.low,
            close: self.close,
            volume: self.volume,
        }
    }
}

pub struct LiveBarBuilder {
    /// 確定済みの 5分足履歴（古い順）
    closed_bars: VecDeque<Bar>,
    /// 保持する最大バー数（インジケーター計算に必要な本数＋余裕分）
    max_history: usize,
    /// 現在形成中の未確定 5分足
    current_bar: Option<BuildingBar>,
    /// 処理済みの最新約定 ID（重複取り込み防止）
    last_exec_id: u64,
    /// 直近に確定処理済みの 5分足タイムスタンプ（同一バーの二重確定防止）
    last_closed_ts: Option<DateTime<Utc>>,
}

impl LiveBarBuilder {
    pub fn new(max_history: usize) -> Self {
        Self {
            closed_bars: VecDeque::with_capacity(max_history + 10),
            max_history,
            current_bar: None,
            last_exec_id: 0,
            last_closed_ts: None,
        }
    }

    pub fn bars(&self) -> Vec<Bar> {
        self.closed_bars.iter().cloned().collect()
    }

    pub async fn warmup(
        &mut self,
        client: &BitflyerClient,
        needed_bars: usize,
        max_pages: usize,
    ) -> Result<()> {
        let target_start = Utc::now() - Duration::minutes((needed_bars as i64 + 2) * 5);
        let mut all_execs: Vec<PublicExecution> = Vec::new();
        let mut before_id: Option<u64> = None;

        println!(
            "[BarBuilder] ウォームアップ開始: 直近 {} 本の5分足を過去約定から構築します...",
            needed_bars
        );

        for page in 0..max_pages {
            let batch = client
                .get_executions(500, before_id, None)
                .await
                .with_context(|| format!("ウォームアップ約定取得エラー (page={})", page))?;

            if batch.is_empty() {
                break;
            }

            let oldest_in_batch = batch.last().unwrap();
            let oldest_time = parse_exec_date(&oldest_in_batch.exec_date)?;
            before_id = Some(oldest_in_batch.id);

            all_execs.extend(batch);

            if oldest_time <= target_start {
                break;
            }

            sleep(std::time::Duration::from_millis(250)).await;
        }

        if all_execs.is_empty() {
            return Err(anyhow!("約定履歴が取得できませんでした"));
        }

        all_execs.sort_by_key(|e| e.id);
        all_execs.dedup_by_key(|e| e.id);

        if let Some(last) = all_execs.last() {
            self.last_exec_id = last.id;
        }

        let mut buckets: BTreeMap<DateTime<Utc>, BuildingBar> = BTreeMap::new();
        for exec in &all_execs {
            let dt = parse_exec_date(&exec.exec_date)?;
            let bar_ts = floor_to_5m(dt);
            buckets
                .entry(bar_ts)
                .and_modify(|b| b.update(exec.price, exec.size))
                .or_insert_with(|| BuildingBar::new(bar_ts, exec.price, exec.size));
        }

        let current_bucket_ts = floor_to_5m(Utc::now());

        for (ts, b) in buckets {
            if ts < current_bucket_ts {
                self.push_closed_bar(b.into_bar());
            } else if ts == current_bucket_ts {
                self.current_bar = Some(b);
            }
        }

        println!(
            "[BarBuilder] ウォームアップ完了: 確定足 {} 本 (最新約定ID: {})",
            self.closed_bars.len(),
            self.last_exec_id
        );

        Ok(())
    }

    pub async fn poll_and_update(&mut self, client: &BitflyerClient) -> Result<Option<Bar>> {
        let mut batch = client.get_executions(500, None, None).await?;
        if batch.is_empty() {
            return Ok(self.check_time_rollover());
        }

        batch.retain(|e| e.id > self.last_exec_id);
        batch.sort_by_key(|e| e.id);

        let mut newly_closed: Option<Bar> = None;

        for exec in batch {
            self.last_exec_id = exec.id;
            let dt = parse_exec_date(&exec.exec_date)?;
            let bar_ts = floor_to_5m(dt);

            if self
                .last_closed_ts
                .map(|last| bar_ts <= last)
                .unwrap_or(false)
            {
                continue;
            }

            match &mut self.current_bar {
                Some(curr) if curr.timestamp == bar_ts => {
                    curr.update(exec.price, exec.size);
                }
                Some(curr) if bar_ts > curr.timestamp => {
                    let finished = curr.clone().into_bar();
                    if self.push_closed_bar(finished.clone()) {
                        newly_closed = Some(finished);
                    }
                    self.current_bar = Some(BuildingBar::new(bar_ts, exec.price, exec.size));
                }
                None => {
                    self.current_bar = Some(BuildingBar::new(bar_ts, exec.price, exec.size));
                }
                _ => {}
            }
        }

        if newly_closed.is_none() {
            newly_closed = self.check_time_rollover();
        }

        Ok(newly_closed)
    }

    fn check_time_rollover(&mut self) -> Option<Bar> {
        let now_bucket = floor_to_5m(Utc::now());
        if let Some(curr) = &self.current_bar {
            if now_bucket > curr.timestamp {
                let finished = curr.clone().into_bar();
                self.current_bar = None;
                if self.push_closed_bar(finished.clone()) {
                    return Some(finished);
                }
            }
        }
        None
    }

    fn push_closed_bar(&mut self, bar: Bar) -> bool {
        if let Some(last_ts) = self.last_closed_ts {
            if bar.timestamp <= last_ts {
                return false;
            }
        }
        self.last_closed_ts = Some(bar.timestamp);
        self.closed_bars.push_back(bar);
        while self.closed_bars.len() > self.max_history {
            self.closed_bars.pop_front();
        }
        true
    }
}
