from .service import post_entry, summarize_entries

def test_post_and_summarize():
    entry = post_entry("REC-1", 500)
    assert summarize_entries([entry]) == 500
