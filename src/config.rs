pub struct StrategyParams {
    // Indicator 設定
    pub ema_short_period: usize,
    pub ema_long_period: usize,
    pub atr_period: usize,
    pub smooth_period: usize,

    // Signal 設定
    pub entry_threshold: f64,
    pub min_atr_pct: f64,

    // Strategy 設定
    pub take_profit_threshold: f64,
    pub stop_loss_pct: f64, // TODO: Stop Loss は固定値で ATR を使っていない
    pub cooldown_bars: usize,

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
            min_atr_pct: 0.002,
            take_profit_threshold: 0.0525, // entry_threshold (0.07) * 75%
            stop_loss_pct: 0.01,
            cooldown_bars: 16,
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
