use chrono::{DateTime, Duration, Timelike, Utc};
use reqwest::blocking::Client;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::error::Error;
use std::thread::sleep;
use std::time::Duration as StdDuration;

use crate::stock::Bar;

#[derive(Debug, Deserialize)]
struct Execution {
    id: u64,
    price: f64,
    size: f64,
    exec_date: String,
}

pub struct BitflyerClient {
    client: Client,
    product_code: String,
}

impl BitflyerClient {
    pub fn new(product_code: &str) -> Self {
        Self {
            client: Client::new(),
            product_code: product_code.to_string(),
        }
    }

    pub fn fetch_1m_bars(&self, lookback_minutes: i64) -> Result<Vec<Bar>, Box<dyn Error>> {
        let cutoff = Utc::now() - Duration::minutes(lookback_minutes);
        let mut before_id: Option<u64> = None;
        let mut all_execs: Vec<(DateTime<Utc>, f64, f64)> = Vec::new();

        loop {
            let mut url = String::from("https://");
            url.push_str("api.bitflyer.com");
            url.push_str("/v1/getexecutions");
            url.push_str("?product_code=");
            url.push_str(&self.product_code);
            url.push_str("&count=500");

            if let Some(id) = before_id {
                url.push_str("&before=");
                url.push_str(&id.to_string());
            }

            let resp: Vec<Execution> = self.client.get(&url).send()?.json()?;
            if resp.is_empty() {
                break;
            }

            let mut reached_cutoff = false;
            for ex in &resp {
                let date_str = if ex.exec_date.ends_with('Z') {
                    ex.exec_date.clone()
                } else {
                    format!("{}Z", ex.exec_date)
                };

                if let Ok(ts) = DateTime::parse_from_rfc3339(&date_str) {
                    let ts_utc = ts.with_timezone(&Utc);
                    if ts_utc < cutoff {
                        reached_cutoff = true;
                        continue;
                    }
                    all_execs.push((ts_utc, ex.price, ex.size));
                }
            }

            before_id = resp.last().map(|e| e.id);
            if reached_cutoff || resp.len() < 500 {
                break;
            }

            sleep(StdDuration::from_millis(650));
        }

        all_execs.reverse();
        Ok(aggregate_to_1m_bars(&all_execs))
    }
}

fn aggregate_to_1m_bars(execs: &[(DateTime<Utc>, f64, f64)]) -> Vec<Bar> {
    let mut map: BTreeMap<DateTime<Utc>, Bar> = BTreeMap::new();

    for &(ts, price, size) in execs {
        let minute_ts = ts
            .with_second(0)
            .and_then(|t| t.with_nanosecond(0))
            .unwrap_or(ts);

        map.entry(minute_ts)
            .and_modify(|b| {
                if price > b.high {
                    b.high = price;
                }
                if price < b.low {
                    b.low = price;
                }
                b.close = price;
                b.volume += size;
            })
            .or_insert(Bar {
                timestamp: minute_ts,
                open: price,
                high: price,
                low: price,
                close: price,
                volume: size,
            });
    }

    map.into_values().collect()
}