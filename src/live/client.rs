use std::time::Duration;

use anyhow::{Context, Ok, Result, anyhow};
use chrono::Utc;
use hmac::{Hmac, KeyInit, Mac};
use reqwest::Client;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::Sha256;
type HmacSha256 = Hmac<Sha256>;

const BASE_URL: &str = "https://api.bitflyer.com";

pub struct BitflyerClient {
    http: Client,
    api_key: Option<String>,
    api_secret: Option<String>,
    pub product_code: String,
}

#[derive(Deserialize)]
pub struct Ticker {
    pub product_code: String,
    pub timestamp: String,
    pub best_bid: f64,
    pub best_ask: f64,
    pub ltp: f64,
    pub volume_by_product: f64,
}

#[derive(Deserialize)]
pub struct PublicExecution {
    pub id: u64,
    pub side: String,
    pub price: f64,
    pub size: f64,
    pub exec_date: String,
}

#[derive(Deserialize)]
pub struct Collateral {
    pub collateral: f64,         // 預入証拠金
    pub open_position_pnl: f64,  // 建玉評価損益
    pub require_collateral: f64, // 必要証拠金
    pub keep_rate: f64,          // 証拠金維持率
}

#[derive(Debug, Deserialize)]
pub struct OpenPosition {
    pub product_code: String,
    pub side: String,
    pub price: f64,
    pub size: f64,
    pub pnl: f64,
}

#[derive(Serialize)]
pub struct SendChildOrderRequest {
    pub product_code: String,
    pub child_order_type: String, // "MARKET" or "LIMIT"
    pub side: String,             // "BUY" or "SELL"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Option<f64>,
    pub size: f64,
    pub minute_to_expire: u32,
    pub time_in_force: String, // "GTC", "IOC", "FOK"
}

#[derive(Deserialize)]
pub struct SendChildOrderResponse {
    pub child_order_acceptance_id: String,
}

#[derive(Serialize)]
struct CancelAllOrdersRequest {
    pub product_code: String,
}

impl BitflyerClient {
    pub fn from_env(product_code: impl Into<String>) -> Result<Self> {
        let api_key = std::env::var("BITFLYER_API_KEY")
            .ok()
            .filter(|s| !s.is_empty());
        let api_secret = std::env::var("BITFLYER_API_SECRET")
            .ok()
            .filter(|s| !s.is_empty());

        let http = Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .context("HTTPクライアントの接続に失敗しました")?;

        Ok(Self {
            http,
            api_key,
            api_secret,
            product_code: product_code.into(),
        })
    }

    pub fn has_credentials(&self) -> bool {
        self.api_key.is_some() && self.api_secret.is_some()
    }

    fn sign(&self, timestamp: &str, method: &str, path: &str, body: &str) -> Result<String> {
        let secret = self
            .api_secret
            .as_deref()
            .ok_or_else(|| anyhow!("BITFLYER_API_SECRETが設定されていません"))?;
        let payload = format!("{}{}{}{}", timestamp, method, path, body);

        let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
            .map_err(|e| anyhow!("HMAC初期化エラー: {}", e))?;
        mac.update(payload.as_bytes());
        Ok(hex::encode(mac.finalize().into_bytes()))
    }

    async fn get_public<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let url = format!("{}{}", BASE_URL, path);
        let res = self
            .http
            .get(url)
            .send()
            .await
            .with_context(|| format!("GET {} 通信エラー", path))?;
        let status = res.status();
        let text = res.text().await?;
        if !status.is_success() {
            return Err(anyhow!("bitFlyer Public API エラー ({}): {}", status, text));
        }

        serde_json::from_str(&text)
            .with_context(|| format!("JSONパースエラー ({}): {}", path, text))
    }

    async fn get_private<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let api_key = self
            .api_key
            .as_deref()
            .ok_or_else(|| anyhow!("BITFLYER_API_KEY が設定されていません"))?;

        let timestamp = Utc::now().timestamp_millis().to_string();
        let signature = self.sign(&timestamp, "GET", path, "")?;
        let url = format!("{}{}", BASE_URL, path);

        let res = self
            .http
            .get(&url)
            .header("ACCESS-KEY", api_key)
            .header("ACCESS-TIMESTAMP", &timestamp)
            .header("ACCESS-SIGN", &signature)
            .send()
            .await
            .with_context(|| format!("Private GET {} 通信エラー", path))?;

        let status = res.status();
        let text = res.text().await?;
        if !status.is_success() {
            return Err(anyhow!(
                "bitFlyer Private API エラー ({}): {}",
                status,
                text
            ));
        }

        serde_json::from_str(&text)
            .with_context(|| format!("JSONパースエラー ({}): {}", path, text))
    }

    async fn post_private<B: Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        body_obj: &B,
    ) -> Result<T> {
        let api_key = self
            .api_key
            .as_deref()
            .ok_or_else(|| anyhow!("BITFLYER_API_KEY が設定されていません"))?;

        let body_str = serde_json::to_string(body_obj)?;
        let timestamp = Utc::now().timestamp_millis().to_string();
        let signature = self.sign(&timestamp, "POST", path, &body_str)?;
        let url = format!("{}{}", BASE_URL, path);

        let res = self
            .http
            .post(&url)
            .header("ACCESS-KEY", api_key)
            .header("ACCESS-TIMESTAMP", &timestamp)
            .header("ACCESS-SIGN", &signature)
            .header("Content-Type", "application/json")
            .body(body_str)
            .send()
            .await
            .with_context(|| format!("Private POST {} 通信エラー", path))?;

        let status = res.status();
        let text = res.text().await?;
        if !status.is_success() {
            return Err(anyhow!(
                "bitFlyer Private API エラー ({}): {}",
                status,
                text
            ));
        }

        if text.is_empty() {
            return serde_json::from_str("null")
                .with_context(|| format!("空レスポンスのパースエラー ({})", path));
        }

        serde_json::from_str(&text)
            .with_context(|| format!("JSONパースエラー ({}): {}", path, text))
    }

    pub async fn get_ticker(&self) -> Result<Ticker> {
        let path = format!("/v1/getticker?product_code={}", self.product_code);
        self.get_public(&path).await
    }

    pub async fn get_executions(
        &self,
        count: u32,
        before: Option<u64>,
        after: Option<u64>,
    ) -> Result<Vec<PublicExecution>> {
        let mut path = format!(
            "/v1/getexecutions?product_code={}&count={}",
            self.product_code, count
        );
        if let Some(b) = before {
            path.push_str(&format!("&before={}", b));
        }
        if let Some(a) = after {
            path.push_str(&format!("&after={}", a));
        }
        self.get_public(&path).await
    }

    pub async fn get_collateral(&self) -> Result<Collateral> {
        self.get_private("/v1/me/getcollateral").await
    }

    pub async fn get_positions(&self) -> Result<Vec<OpenPosition>> {
        let path = format!("/v1/me/getpositions?product_code={}", self.product_code);
        self.get_private(&path).await
    }

    pub async fn send_market_order(&self, side: &str, size: f64) -> Result<SendChildOrderResponse> {
        let rounded_size = (size * 1000.0).round() / 1000.0;
        if rounded_size < 0.001 {
            return Err(anyhow!("注文サイズが最小単位(0.001)未満です: {}", size));
        }

        let req = SendChildOrderRequest {
            product_code: self.product_code.clone(),
            child_order_type: "MARKET".to_string(),
            side: side.to_string(),
            price: None,
            size: rounded_size,
            minute_to_expire: 10,
            time_in_force: "GTC".to_string(),
        };

        self.post_private("/v1/me/sendchildorder", &req).await
    }

    pub async fn cancel_all_orders(&self) -> Result<()> {
        let req = CancelAllOrdersRequest {
            product_code: self.product_code.clone(),
        };
        let _: serde_json::Value = self
            .post_private("/v1/me/cancelallchildorders", &req)
            .await?;
        Ok(())
    }
}
