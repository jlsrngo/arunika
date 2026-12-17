use axum::{
    extract::Path as AxumPath,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, post},
    Json, Router,
};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::paths::{arunika_data_dir, gen_id, now_ms};
use crate::session::message::emit_event;

const DEFAULT_TTL_SECS: u64 = 300;
const MIN_TTL_SECS: u64 = 30;
const MAX_TTL_SECS: u64 = 3600;
const MAX_PAIRING_ATTEMPTS: u32 = 5;
const CODE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

static STORE_LOCK: Mutex<()> = Mutex::new(());
static TOKEN_CACHE: OnceLock<Mutex<Option<Vec<PairedDevice>>>> = OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingChallenge {
    pub id: String,
    pub code: String,
    pub label: String,
    pub scopes: Vec<String>,
    pub created_ms: u64,
    pub expires_ms: u64,
    pub attempts: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedDevice {
    pub id: String,
    pub name: String,
    pub token_hash: String,
    pub token_prefix: String,
    pub scopes: Vec<String>,
    pub created_ms: u64,
    pub last_used_ms: Option<u64>,
    pub revoked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicPairedDevice {
    pub id: String,
    pub name: String,
    pub token_prefix: String,
    pub scopes: Vec<String>,
    pub created_ms: u64,
    pub last_used_ms: Option<u64>,
    pub revoked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicChallengeSummary {
    pub id: String,
    pub label: String,
    pub scopes: Vec<String>,
    pub created_ms: u64,
    pub expires_ms: u64,
    pub attempts: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PairingStore {
    #[serde(default)]
    pub challenges: Vec<PairingChallenge>,
    #[serde(default)]
    pub devices: Vec<PairedDevice>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingCompleteResult {
    pub device: PublicPairedDevice,
    pub token: String,
}

fn token_cache() -> &'static Mutex<Option<Vec<PairedDevice>>> {
    TOKEN_CACHE.get_or_init(|| Mutex::new(None))
}

fn invalidate_token_cache() {
    if let Ok(mut guard) = token_cache().lock() {
        *guard = None;
    }
}

pub fn default_store_path() -> PathBuf {
    arunika_data_dir().join("pairing.json")
}

pub fn load_store_from(path: &Path) -> PairingStore {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return PairingStore::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_store_to(path: &Path, store: &PairingStore) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let body = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    std::fs::write(path, body).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn random_bytes(len: usize) -> Result<Vec<u8>, String> {
    #[link(name = "bcrypt")]
    extern "system" {
        fn BCryptGenRandom(
            h_algorithm: *mut core::ffi::c_void,
            pb_buffer: *mut u8,
            cb_buffer: u32,
            dw_flags: u32,
        ) -> i32;
    }
    let mut buf = vec![0u8; len];
    let status = unsafe {
        BCryptGenRandom(
            core::ptr::null_mut(),
            buf.as_mut_ptr(),
            len as u32,
            2,
        )
    };
    if status == 0 {
        Ok(buf)
    } else {
        Err(format!("BCryptGenRandom failed: {}", status))
    }
}

#[cfg(not(windows))]
fn random_bytes(len: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut buf = vec![0u8; len];
    let mut f = std::fs::File::open("/dev/urandom").map_err(|e| e.to_string())?;
    f.read_exact(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

fn generate_pairing_code() -> Result<String, String> {
    let bytes = random_bytes(8)?;
    let mut raw = String::with_capacity(9);
    for (idx, b) in bytes.into_iter().enumerate() {
        if idx == 4 {
            raw.push('-');
        }
        let ch = CODE_ALPHABET[(b as usize) % CODE_ALPHABET.len()] as char;
        raw.push(ch);
    }
    Ok(raw)
}

fn generate_bearer_token() -> Result<String, String> {
    let bytes = random_bytes(32)?;
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
    Ok(format!("ark_pair_{}", encoded))
}

pub fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn normalize_code(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn sanitize_scopes(scopes: Option<Vec<String>>) -> Vec<String> {
    let valid = ["read", "write", "pty", "automation", "admin"];
    let list: Vec<String> = scopes
        .unwrap_or_default()
        .into_iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| valid.contains(&s.as_str()))
        .collect();
    if list.is_empty() {
        vec!["read".to_string(), "write".to_string()]
    } else {
        list
    }
}

fn to_public_device(d: &PairedDevice) -> PublicPairedDevice {
    PublicPairedDevice {
        id: d.id.clone(),
        name: d.name.clone(),
        token_prefix: d.token_prefix.clone(),
        scopes: d.scopes.clone(),
        created_ms: d.created_ms,
        last_used_ms: d.last_used_ms,
        revoked: d.revoked,
    }
}

fn prune_expired(store: &mut PairingStore, now: u64) {
    store.challenges.retain(|c| c.expires_ms > now && c.attempts < MAX_PAIRING_ATTEMPTS);
}

pub fn create_challenge_at(
    path: &Path,
    label: &str,
    ttl_secs: Option<u64>,
    scopes: Option<Vec<String>>,
) -> Result<PairingChallenge, String> {
    let now = now_ms();
    let ttl = ttl_secs
        .unwrap_or(DEFAULT_TTL_SECS)
        .clamp(MIN_TTL_SECS, MAX_TTL_SECS);
    let clean_label = if label.trim().is_empty() {
        "Remote Client".to_string()
    } else {
        label.trim().chars().take(80).collect()
    };
    let code = generate_pairing_code()?;
    let challenge = PairingChallenge {
        id: gen_id("pair"),
        code,
        label: clean_label,
        scopes: sanitize_scopes(scopes),
        created_ms: now,
        expires_ms: now + ttl * 1000,
        attempts: 0,
    };
    let _g = STORE_LOCK.lock().map_err(|e| e.to_string())?;
    let mut store = load_store_from(path);
    prune_expired(&mut store, now);
    store.challenges.push(challenge.clone());
    save_store_to(path, &store)?;
    Ok(challenge)
}

pub fn complete_pairing_at(
    path: &Path,
    code: &str,
    device_name: &str,
) -> Result<PairingCompleteResult, String> {
    let norm = normalize_code(code);
    if norm.len() < 6 {
        return Err("Invalid pairing code".to_string());
    }
    let now = now_ms();
    let _g = STORE_LOCK.lock().map_err(|e| e.to_string())?;
    let mut store = load_store_from(path);
    prune_expired(&mut store, now);

    let mut matched_idx = None;
    for (idx, ch) in store.challenges.iter().enumerate() {
        let ch_norm = normalize_code(&ch.code);
        if constant_time_eq(ch_norm.as_bytes(), norm.as_bytes()) {
            matched_idx = Some(idx);
            break;
        }
    }

    let Some(idx) = matched_idx else {
        for ch in &mut store.challenges {
            ch.attempts = ch.attempts.saturating_add(1);
        }
        prune_expired(&mut store, now);
        let _ = save_store_to(path, &store);
        return Err("Invalid or expired pairing code".to_string());
    };

    let ch = store.challenges.remove(idx);
    let token = generate_bearer_token()?;
    let token_hash = sha256_hex(&token);
    let token_prefix: String = token.chars().take(13).collect();
    let clean_name = if device_name.trim().is_empty() {
        ch.label
    } else {
        device_name.trim().chars().take(80).collect()
    };

    let device = PairedDevice {
        id: gen_id("dev"),
        name: clean_name,
        token_hash,
        token_prefix,
        scopes: ch.scopes,
        created_ms: now,
        last_used_ms: Some(now),
        revoked: false,
    };
    let pub_dev = to_public_device(&device);
    store.devices.push(device);
    save_store_to(path, &store)?;
    invalidate_token_cache();

    Ok(PairingCompleteResult {
        device: pub_dev,
        token,
    })
}

pub fn verify_bearer_token_at(path: &Path, raw_token: &str) -> Option<PublicPairedDevice> {
    let trimmed = raw_token.trim();
    if trimmed.is_empty() || !trimmed.starts_with("ark_pair_") {
        return None;
    }
    let candidate_hash = sha256_hex(trimmed);
    let _g = STORE_LOCK.lock().ok()?;
    let mut store = load_store_from(path);
    let mut matched_idx = None;
    for (idx, dev) in store.devices.iter().enumerate() {
        if !dev.revoked && constant_time_eq(dev.token_hash.as_bytes(), candidate_hash.as_bytes()) {
            matched_idx = Some(idx);
            break;
        }
    }
    let idx = matched_idx?;
    store.devices[idx].last_used_ms = Some(now_ms());
    let pub_dev = to_public_device(&store.devices[idx]);
    let _ = save_store_to(path, &store);
    Some(pub_dev)
}

pub fn verify_bearer_token(raw_token: &str) -> Option<PublicPairedDevice> {
    let trimmed = raw_token.trim();
    if trimmed.is_empty() || !trimmed.starts_with("ark_pair_") {
        return None;
    }
    let candidate_hash = sha256_hex(trimmed);

    if let Ok(mut guard) = token_cache().lock() {
        if guard.is_none() {
            let store = load_store_from(&default_store_path());
            *guard = Some(store.devices);
        }
        if let Some(devices) = guard.as_ref() {
            for dev in devices {
                if !dev.revoked
                    && constant_time_eq(dev.token_hash.as_bytes(), candidate_hash.as_bytes())
                {
                    return Some(to_public_device(dev));
                }
            }
        }
    }
    None
}

pub fn active_counts_at(path: &Path) -> (usize, usize) {
    let now = now_ms();
    let store = load_store_from(path);
    let pending = store
        .challenges
        .iter()
        .filter(|c| c.expires_ms > now && c.attempts < MAX_PAIRING_ATTEMPTS)
        .count();
    let paired = store.devices.iter().filter(|d| !d.revoked).count();
    (pending, paired)
}

pub fn active_counts() -> (usize, usize) {
    active_counts_at(&default_store_path())
}

pub fn revoke_device_at(path: &Path, device_id: &str) -> Result<bool, String> {
    let _g = STORE_LOCK.lock().map_err(|e| e.to_string())?;
    let mut store = load_store_from(path);
    let mut found = false;
    for dev in &mut store.devices {
        if dev.id == device_id && !dev.revoked {
            dev.revoked = true;
            found = true;
        }
    }
    if !found {
        return Err("Paired device not found".to_string());
    }
    save_store_to(path, &store)?;
    invalidate_token_cache();
    Ok(true)
}

pub fn cancel_challenge_at(path: &Path, challenge_id: &str) -> Result<bool, String> {
    let _g = STORE_LOCK.lock().map_err(|e| e.to_string())?;
    let mut store = load_store_from(path);
    let before = store.challenges.len();
    store.challenges.retain(|c| c.id != challenge_id);
    if store.challenges.len() == before {
        return Err("Pairing challenge not found".to_string());
    }
    save_store_to(path, &store)?;
    Ok(true)
}

pub fn list_pairing_summary_at(path: &Path) -> Value {
    let now = now_ms();
    let store = load_store_from(path);
    let challenges: Vec<PublicChallengeSummary> = store
        .challenges
        .iter()
        .filter(|c| c.expires_ms > now && c.attempts < MAX_PAIRING_ATTEMPTS)
        .map(|c| PublicChallengeSummary {
            id: c.id.clone(),
            label: c.label.clone(),
            scopes: c.scopes.clone(),
            created_ms: c.created_ms,
            expires_ms: c.expires_ms,
            attempts: c.attempts,
        })
        .collect();
    let devices: Vec<PublicPairedDevice> = store.devices.iter().map(to_public_device).collect();
    json!({
        "challenges": challenges,
        "devices": devices
    })
}

async fn handle_list() -> Response {
    Json(list_pairing_summary_at(&default_store_path())).into_response()
}

async fn handle_create(body: Option<Json<Value>>) -> Response {
    let payload = body.map(|b| b.0).unwrap_or_else(|| json!({}));
    let label = payload
        .get("label")
        .or_else(|| payload.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("Remote Client");
    let ttl_secs = payload
        .get("ttl_secs")
        .or_else(|| payload.get("ttlSecs"))
        .and_then(|v| v.as_u64());
    let scopes = payload
        .get("scopes")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|s| s.as_str().map(|x| x.to_string()))
                .collect()
        });

    match create_challenge_at(&default_store_path(), label, ttl_secs, scopes) {
        Ok(challenge) => {
            emit_event(
                "global",
                "pairing.created",
                json!({
                    "id": challenge.id,
                    "label": challenge.label,
                    "expiresMs": challenge.expires_ms
                }),
            );
            Json(challenge).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

async fn handle_complete(Json(body): Json<Value>) -> Response {
    let code = body.get("code").and_then(|v| v.as_str()).unwrap_or("");
    let device_name = body
        .get("deviceName")
        .or_else(|| body.get("device_name"))
        .or_else(|| body.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("");

    match complete_pairing_at(&default_store_path(), code, device_name) {
        Ok(res) => {
            emit_event(
                "global",
                "pairing.completed",
                json!({
                    "deviceId": res.device.id,
                    "name": res.device.name
                }),
            );
            Json(res).into_response()
        }
        Err(e) => (StatusCode::UNAUTHORIZED, Json(json!({ "error": e }))).into_response(),
    }
}

async fn handle_revoke(AxumPath(id): AxumPath<String>) -> Response {
    let path = default_store_path();
    if id.starts_with("pair_") {
        return match cancel_challenge_at(&path, &id) {
            Ok(cancelled) => Json(json!({ "cancelled": cancelled })).into_response(),
            Err(e) => (StatusCode::NOT_FOUND, Json(json!({ "error": e }))).into_response(),
        };
    }
    match revoke_device_at(&path, &id) {
        Ok(revoked) => {
            emit_event("global", "pairing.revoked", json!({ "deviceId": id }));
            Json(json!({ "revoked": revoked })).into_response()
        }
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({ "error": e }))).into_response(),
    }
}

pub fn router() -> Router {
    Router::new()
        .route("/api/pairing", get(handle_list).post(handle_create))
        .route("/pairing", get(handle_list).post(handle_create))
        .route("/api/pairing/create", post(handle_create))
        .route("/pairing/create", post(handle_create))
        .route("/api/pairing/complete", post(handle_complete))
        .route("/pairing/complete", post(handle_complete))
        .route("/api/pairing/verify", post(handle_complete))
        .route("/pairing/verify", post(handle_complete))
        .route("/api/pairing/:id", delete(handle_revoke))
        .route("/pairing/:id", delete(handle_revoke))
        .route("/api/pairing/devices/:id", delete(handle_revoke))
        .route("/pairing/devices/:id", delete(handle_revoke))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store_path(suffix: &str) -> PathBuf {
        std::env::temp_dir().join(format!("arunika_pairing_test_{}_{}.json", suffix, now_ms()))
    }

    #[test]
    fn test_pairing_challenge_complete_verify_and_revoke() {
        let path = temp_store_path("lifecycle");
        let ch = create_challenge_at(&path, "Tablet", Some(120), None).unwrap();
        assert!(ch.code.contains('-'));
        assert_eq!(active_counts_at(&path), (1, 0));

        let unformatted = ch.code.replace('-', "").to_lowercase();
        let completed = complete_pairing_at(&path, &unformatted, "iPad Pro").unwrap();
        assert!(completed.token.starts_with("ark_pair_"));
        assert_eq!(completed.device.name, "iPad Pro");
        assert_eq!(active_counts_at(&path), (0, 1));

        let store = load_store_from(&path);
        assert_ne!(store.devices[0].token_hash, completed.token);

        let verified = verify_bearer_token_at(&path, &completed.token);
        assert!(verified.is_some());
        assert_eq!(verified.unwrap().id, completed.device.id);

        assert!(complete_pairing_at(&path, &ch.code, "Replay").is_err());

        assert!(revoke_device_at(&path, &completed.device.id).unwrap());
        assert!(verify_bearer_token_at(&path, &completed.token).is_none());
        assert_eq!(active_counts_at(&path), (0, 0));

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn test_pairing_locks_after_five_failed_attempts() {
        let path = temp_store_path("attempts");
        let ch = create_challenge_at(&path, "Phone", Some(120), None).unwrap();
        for _ in 0..MAX_PAIRING_ATTEMPTS {
            assert!(complete_pairing_at(&path, "ZZZZ-ZZZZ", "Attacker").is_err());
        }
        assert!(complete_pairing_at(&path, &ch.code, "Phone").is_err());
        assert_eq!(active_counts_at(&path), (0, 0));
        let _ = std::fs::remove_file(path);
    }
}
