use crate::invoice::{calculate_total, Invoice};

#[test]
fn invoice_total_adds_tax() {
    let inv = Invoice {
        number: "INV-9001".to_string(),
        subtotal: 1000,
    };
    assert_eq!(calculate_total(&inv), 1110);
}
