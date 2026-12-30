use chrono::{DateTime, Utc};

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

pub struct TradeRecord {
    pub side: PositionSide,
    pub entry_time: DateTime<Utc>,
    pub entry_price: f64,
    pub exit_time: DateTime<Utc>,
    pub exit_price: f64,
    pub pnl: f64,
}
