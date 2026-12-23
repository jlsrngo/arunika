use arunika_llm_runtime::cred_store::is_safe_browser_url;

#[test]
fn a6_is_safe_browser_url_rejects_cmd_injection_and_bad_schemes() {
    assert!(is_safe_browser_url("https://example.com/oauth?code=abc"));
    assert!(is_safe_browser_url("http://127.0.0.1:4096/callback"));
    assert!(!is_safe_browser_url("https://x/&calc"));
    assert!(!is_safe_browser_url("https://x/|dir"));
    assert!(!is_safe_browser_url("https://x/^"));
    assert!(!is_safe_browser_url("https://x/%PATH%"));
    assert!(!is_safe_browser_url("javascript:alert(1)"));
    assert!(!is_safe_browser_url("file:///etc/passwd"));
    assert!(!is_safe_browser_url("https://example.com/a b"));
    assert!(!is_safe_browser_url("https://example.com/a\nb"));
    assert!(!is_safe_browser_url(&format!("https://example.com/{}", "a".repeat(2050))));
}
