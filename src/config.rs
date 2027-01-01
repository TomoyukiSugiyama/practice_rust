pub struct StrategyParams {
    // Indicator 設定
    pub ema_short_period: usize,
    pub ema_long_period: usize,
    pub atr_period: usize,
    pub smooth_period: usize, // モメンタムのノイズをスムージングする

    // Signal 設定
    pub entry_threshold: f64,
    pub max_entry_threshold: f64, // 急激なスパイクで騙しにあわないようにする除外フィルタ
    pub min_atr_pct: f64, // レンジ相場で連続して負けないようにする除外フィルタ

    // Strategy 設定
    pub take_profit_threshold: f64, // 勝っている時に一定の利益を確保する
    pub stop_loss_pct: f64, // TODO: Stop Loss は固定値で ATR を使っていない
    pub cooldown_bars: usize, // 連続して負けることを防ぐ

    // 取引コスト設定
    pub fee_rate: f64,
    pub slippage_rate: f64,
}

impl Default for StrategyParams {
    fn default() -> Self {
        Self {
            ema_short_period: 8,
            ema_long_period: 21,
            atr_period: 14,
            smooth_period: 3,
            entry_threshold: 0.07,
            max_entry_threshold: 0.14,
            min_atr_pct: 0.002,
            take_profit_threshold: 0.0525, // entry_threshold (0.07) * 75%
            stop_loss_pct: 0.01,
            cooldown_bars: 16, // 1h20m : bar(5min) x 16
            fee_rate: 0.00,
            slippage_rate: 0.0002,
        }
    }
}

impl StrategyParams {
    pub fn exec_buy_plice(&self, raw_price: f64) -> f64 {
        raw_price * (1.0 + self.slippage_rate)
    }

    pub fn exec_sell_plice(&self, raw_price: f64) -> f64 {
        raw_price * (1.0 - self.slippage_rate)
    }

    pub fn calc_round_trip_fee(&self, entry_exec: f64, exit_exec: f64) -> f64 {
        (entry_exec + exit_exec) * self.fee_rate
    }
}

pub struct AccountConfig {
    pub initial_capital: f64,
    pub target_anual_roi: f64,
    pub max_dd_limit_pct: f64,
    pub risk_per_trade_pct: f64,
    pub min_lot: f64,
    pub max_lot: f64,
}

impl Default for AccountConfig {
    fn default() -> Self {
        Self {
            initial_capital: 10_000.0,
            target_anual_roi: 0.30,
            max_dd_limit_pct: 0.10,
            risk_per_trade_pct: 0.01,
            min_lot: 0.001,
            max_lot: 1.00,
        }
    }
}

impl AccountConfig {
    pub fn calc_lot_size(&self, current_equity: f64, entry_price: f64, stop_loss_pct: f64) -> f64 {
        if entry_price <= 0.0 || stop_loss_pct <= 0.0 || current_equity <= 0.0 {
            return 0.0;
        }

        let allowed_loss_jpy = current_equity * self.risk_per_trade_pct;
        let loss_per_btc = entry_price * stop_loss_pct;
        let raw_lot = allowed_loss_jpy / loss_per_btc;
        let floored_lot = (raw_lot * 100.0).floor() / 100.0;
        if floored_lot < self.min_lot {
            self.min_lot
        } else {
            floored_lot.min(self.max_lot)
        }
    }
}
