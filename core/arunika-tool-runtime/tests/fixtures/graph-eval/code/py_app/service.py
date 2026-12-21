from .models import LedgerEntry, validate_amount

def post_entry(record_id, amount):
    if not validate_amount(amount):
        raise ValueError("invalid")
    return LedgerEntry(record_id, amount)

def summarize_entries(entries):
    return sum(item.amount for item in entries)
