use crate::pricing::{round_currency, PriceRule, StandardPricing};

pub struct Invoice {
    pub number: String,
    pub subtotal: u64,
}

pub fn calculate_total(inv: &Invoice) -> u64 {
    let rule = StandardPricing { rate_pct: 11 };
    let tax = rule.compute_tax(inv.subtotal);
    round_currency(inv.subtotal + tax)
}

pub fn format_summary(inv: &Invoice) -> String {
    format!("{}:{}", inv.number, calculate_total(inv))
}
