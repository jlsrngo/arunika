pub mod addr;
pub mod value;

pub use addr::{col_to_letters, letters_to_col, parse_a1_prefix, CellRef, RangeRef, MAX_COLS, MAX_ROWS};
pub use value::GridValue;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cell_ref_and_range_roundtrip() {
        let c = CellRef::parse("AB12").unwrap();
        assert_eq!(c, CellRef::new(11, 27));
        assert_eq!(c.a1(), "AB12");

        let r = RangeRef::parse("B2:D5").unwrap();
        assert_eq!(r.height(), 4);
        assert_eq!(r.width(), 3);
        assert_eq!(r.count(), 12);
        assert!(r.contains(CellRef::new(2, 2)));
        assert!(!r.contains(CellRef::new(0, 0)));
    }

    #[test]
    fn grid_value_parses_types() {
        assert!(GridValue::from_input("  ").is_empty());
        assert_eq!(GridValue::from_input("42"), GridValue::Number(42.0));
        assert_eq!(GridValue::from_input("true"), GridValue::Bool(true));
        assert_eq!(GridValue::from_input("Coffee").as_display_string(), "Coffee");
    }
}
