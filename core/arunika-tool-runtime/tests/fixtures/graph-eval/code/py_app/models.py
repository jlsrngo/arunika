class BaseRecord:
    def __init__(self, record_id):
        self.record_id = record_id

class LedgerEntry(BaseRecord):
    def __init__(self, record_id, amount):
        super().__init__(record_id)
        self.amount = amount

def validate_amount(amount):
    return amount > 0
