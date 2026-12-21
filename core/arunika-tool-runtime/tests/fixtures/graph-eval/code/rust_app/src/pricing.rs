pub trait PriceRule {
    fn compute_tax(&self, subtotal: u64) -> u64;
}

pub struct StandardPricing {
    pub rate_pct: u64,
}

impl PriceRule for StandardPricing {
    fn compute_tax(&self, subtotal: u64) -> u64 {
        subtotal * self.rate_pct / 100
    }
}

pub fn round_currency(value: u64) -> u64 {
    value
}
