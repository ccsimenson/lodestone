//! Ostryx Lodestone Server-Side Licensing Microservice (`server/src/main.rs`).
//!
//! Handles:
//! 1. `POST /webhooks/paddle`: Listens for Paddle's `transaction.completed`, verifies HMAC-SHA256
//!    `Paddle-Signature` header, parses purchased quantity from `items[0].quantity`, generates
//!    secure `OSTRYX-XXXX-XXXX-XXXX` license keys, and stores them in PostgreSQL with idempotency.
//! 2. `POST /api/v1/activate`: Validates license keys, binds node-locked hardware fingerprints,
//!    and issues cryptographically signed offline-verifiable Ed25519 (EdDSA) JWTs to the client.
//! 3. `GET /health`: Health check endpoint.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::env;
use std::ffi::{c_char, c_int, c_uchar, c_uint, c_void, CStr, CString};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::ptr;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

// --- OpenSSL libcrypto.so.3 FFI ---
#[link(name = "crypto")]
extern "C" {
    fn EVP_sha256() -> *const c_void;
    fn HMAC(
        evp_md: *const c_void,
        key: *const c_void,
        key_len: c_int,
        data: *const c_uchar,
        data_len: usize,
        md: *mut c_uchar,
        md_len: *mut c_uint,
    ) -> *mut c_uchar;
    fn RAND_bytes(buf: *mut c_uchar, num: c_int) -> c_int;

    // Asymmetric Ed25519 Signing FFI
    fn EVP_PKEY_new_raw_private_key(
        type_: c_int,
        e: *mut c_void,
        key: *const c_uchar,
        keylen: usize,
    ) -> *mut c_void;
    fn EVP_MD_CTX_new() -> *mut c_void;
    fn EVP_MD_CTX_free(ctx: *mut c_void);
    fn EVP_DigestSignInit(
        ctx: *mut c_void,
        pctx: *mut *mut c_void,
        type_: *const c_void,
        e: *mut c_void,
        pkey: *mut c_void,
    ) -> c_int;
    fn EVP_DigestSign(
        ctx: *mut c_void,
        sigret: *mut c_uchar,
        siglen: *mut usize,
        tbs: *const c_uchar,
        tbslen: usize,
    ) -> c_int;
    fn EVP_PKEY_free(pkey: *mut c_void);
}

const NID_ED25519: c_int = 1087;

// --- PostgreSQL libpq.so.5 FFI ---
#[link(name = "pq")]
extern "C" {
    fn PQconnectdb(conninfo: *const c_char) -> *mut c_void;
    fn PQstatus(conn: *const c_void) -> c_int;
    fn PQerrorMessage(conn: *const c_void) -> *const c_char;
    fn PQfinish(conn: *mut c_void);
    fn PQexec(conn: *mut c_void, query: *const c_char) -> *mut c_void;
    fn PQexecParams(
        conn: *mut c_void,
        command: *const c_char,
        nParams: c_int,
        paramTypes: *const c_void,
        paramValues: *const *const c_char,
        paramLengths: *const c_int,
        paramFormats: *const c_int,
        resultFormat: c_int,
    ) -> *mut c_void;
    fn PQresultStatus(res: *const c_void) -> c_int;
    fn PQresultErrorMessage(res: *const c_void) -> *const c_char;
    fn PQntuples(res: *const c_void) -> c_int;
    fn PQgetvalue(res: *const c_void, tup_num: c_int, field_num: c_int) -> *const c_char;
    fn PQclear(res: *mut c_void);
}

const CONNECTION_OK: c_int = 0;
const PGRES_COMMAND_OK: c_int = 1;
const PGRES_TUPLES_OK: c_int = 2;

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let mut out_len: c_uint = 32;
    unsafe {
        let md = EVP_sha256();
        HMAC(
            md,
            key.as_ptr() as *const c_void,
            key.len() as c_int,
            data.as_ptr(),
            data.len(),
            out.as_mut_ptr(),
            &mut out_len,
        );
    }
    out
}

fn constant_time_compare(a: &str, b: &str) -> bool {
    let a_bytes = a.as_bytes();
    let b_bytes = b.as_bytes();
    if a_bytes.len() != b_bytes.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a_bytes.iter().zip(b_bytes.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn generate_secure_license_key() -> String {
    const CHARSET: &[u8] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ"; // 32 unambiguous chars
    let mut random_bytes = [0u8; 12];
    unsafe {
        let _ = RAND_bytes(random_bytes.as_mut_ptr(), 12);
    }
    let mut key_chars = Vec::with_capacity(12);
    for b in random_bytes {
        let idx = (b as usize) % CHARSET.len();
        key_chars.push(CHARSET[idx] as char);
    }
    format!(
        "OSTRYX-{}-{}-{}",
        &key_chars[0..4].iter().collect::<String>(),
        &key_chars[4..8].iter().collect::<String>(),
        &key_chars[8..12].iter().collect::<String>()
    )
}

fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let mut s = input.replace('-', "+").replace('_', "/");
    s.retain(|c| !c.is_whitespace());
    while s.len() % 4 != 0 {
        s.push('=');
    }
    const TABLE: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0;

    for &b in bytes {
        if b == b'=' {
            break;
        }
        let val = TABLE.find(b as char)? as u32;
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn parse_ed25519_private_key(input: &str) -> Option<[u8; 32]> {
    let trimmed = input.trim();
    if trimmed.contains("-----BEGIN") {
        let b64: String = trimmed
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.starts_with("-----") && !l.is_empty())
            .collect();
        let der = base64_decode(&b64)?;
        if der.len() == 48 {
            let mut seed = [0u8; 32];
            seed.copy_from_slice(&der[16..48]);
            return Some(seed);
        } else if der.len() >= 32 {
            let mut seed = [0u8; 32];
            seed.copy_from_slice(&der[der.len() - 32..]);
            return Some(seed);
        }
        return None;
    }
    hex_to_32_bytes(trimmed)
}

fn hex_to_32_bytes(hex: &str) -> Option<[u8; 32]> {
    let clean = hex.trim();
    if clean.len() != 64 {
        return None;
    }
    let mut bytes = [0u8; 32];
    for i in 0..32 {
        bytes[i] = u8::from_str_radix(&clean[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(bytes)
}

fn ed25519_sign(private_key_bytes: &[u8; 32], data: &[u8]) -> Option<[u8; 64]> {
    unsafe {
        let pkey = EVP_PKEY_new_raw_private_key(
            NID_ED25519,
            ptr::null_mut(),
            private_key_bytes.as_ptr(),
            private_key_bytes.len(),
        );
        if pkey.is_null() {
            return None;
        }

        let ctx = EVP_MD_CTX_new();
        if ctx.is_null() {
            EVP_PKEY_free(pkey);
            return None;
        }

        if EVP_DigestSignInit(ctx, ptr::null_mut(), ptr::null(), ptr::null_mut(), pkey) != 1 {
            EVP_MD_CTX_free(ctx);
            EVP_PKEY_free(pkey);
            return None;
        }

        let mut sig = [0u8; 64];
        let mut sig_len = 64usize;
        let res = EVP_DigestSign(
            ctx,
            sig.as_mut_ptr(),
            &mut sig_len,
            data.as_ptr(),
            data.len(),
        );

        EVP_MD_CTX_free(ctx);
        EVP_PKEY_free(pkey);

        if res == 1 && sig_len == 64 {
            Some(sig)
        } else {
            None
        }
    }
}

fn base64_url_encode(input: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    let len = input.len();
    let mut i = 0;
    while i < len {
        let b0 = input[i];
        let b1 = if i + 1 < len { input[i + 1] } else { 0 };
        let b2 = if i + 2 < len { input[i + 2] } else { 0 };

        let idx0 = (b0 >> 2) as usize;
        let idx1 = (((b0 & 0x03) << 4) | (b1 >> 4)) as usize;
        let idx2 = (((b1 & 0x0F) << 2) | (b2 >> 6)) as usize;
        let idx3 = (b2 & 0x3F) as usize;

        out.push(TABLE[idx0] as char);
        out.push(TABLE[idx1] as char);
        if i + 1 < len {
            out.push(TABLE[idx2] as char);
        }
        if i + 2 < len {
            out.push(TABLE[idx3] as char);
        }
        i += 3;
    }
    out
}

#[derive(Clone)]
struct DbPool {
    conn_str: String,
    conn: Arc<Mutex<Option<*mut c_void>>>,
    in_memory_fallback: Arc<Mutex<HashMap<String, LicenseRecord>>>,
}

#[derive(Clone, Serialize, Deserialize)]
struct LicenseRecord {
    id: i64,
    paddle_transaction_id: String,
    customer_email: String,
    license_key: String,
    status: String,
    hardware_fingerprint: Option<String>,
    tier: String,
    created_at: u64,
    activated_at: Option<u64>,
}

impl DbPool {
    fn new(conn_str: &str) -> Self {
        let pool = Self {
            conn_str: conn_str.to_string(),
            conn: Arc::new(Mutex::new(None)),
            in_memory_fallback: Arc::new(Mutex::new(HashMap::new())),
        };
        pool.try_connect();
        pool.init_schema();
        pool
    }

    fn try_connect(&self) -> bool {
        let mut lock = self.conn.lock().unwrap();
        if lock.is_some() {
            return true;
        }
        let c_conn_str = CString::new(self.conn_str.as_str()).unwrap();
        unsafe {
            let conn = PQconnectdb(c_conn_str.as_ptr());
            if PQstatus(conn) == CONNECTION_OK {
                *lock = Some(conn);
                println!("[DB] Successfully connected to PostgreSQL at {}", self.conn_str);
                true
            } else {
                let err_ptr = PQerrorMessage(conn);
                let err_msg = if !err_ptr.is_null() {
                    CStr::from_ptr(err_ptr).to_string_lossy()
                } else {
                    "unknown error".into()
                };
                println!("[DB] Warning: PostgreSQL not reachable ({}) — activating in-memory failover ledger.", err_msg.trim());
                PQfinish(conn);
                false
            }
        }
    }

    fn init_schema(&self) {
        let lock = self.conn.lock().unwrap();
        if let Some(conn) = *lock {
            let ddl = CString::new(
                "CREATE TABLE IF NOT EXISTS ostryx_licenses (
                    id SERIAL PRIMARY KEY,
                    paddle_transaction_id VARCHAR(128) NOT NULL,
                    paddle_customer_id VARCHAR(128),
                    customer_email VARCHAR(255) NOT NULL,
                    license_key VARCHAR(64) NOT NULL UNIQUE,
                    status VARCHAR(32) NOT NULL DEFAULT 'issued',
                    hardware_fingerprint VARCHAR(128),
                    tier VARCHAR(32) NOT NULL DEFAULT 'pro',
                    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                    activated_at TIMESTAMPTZ,
                    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
                );
                CREATE INDEX IF NOT EXISTS idx_ostryx_licenses_key ON ostryx_licenses(license_key);
                CREATE INDEX IF NOT EXISTS idx_ostryx_licenses_txn ON ostryx_licenses(paddle_transaction_id);"
            ).unwrap();
            unsafe {
                let res = PQexec(conn, ddl.as_ptr());
                let st = PQresultStatus(res);
                if st != PGRES_COMMAND_OK {
                    let err = CStr::from_ptr(PQresultErrorMessage(res)).to_string_lossy();
                    eprintln!("[DB] Schema init error: {}", err);
                }
                PQclear(res);
            }
        }
    }

    fn get_licenses_by_txn(&self, txn_id: &str) -> Vec<LicenseRecord> {
        let lock = self.conn.lock().unwrap();
        if let Some(conn) = *lock {
            let query = CString::new(
                "SELECT id, paddle_transaction_id, customer_email, license_key, status, hardware_fingerprint, tier \
                 FROM ostryx_licenses WHERE paddle_transaction_id = $1"
            ).unwrap();
            let c_txn = CString::new(txn_id).unwrap();
            let param_values = [c_txn.as_ptr()];
            unsafe {
                let res = PQexecParams(
                    conn,
                    query.as_ptr(),
                    1,
                    ptr::null(),
                    param_values.as_ptr(),
                    ptr::null(),
                    ptr::null(),
                    0,
                );
                if PQresultStatus(res) == PGRES_TUPLES_OK {
                    let rows = PQntuples(res);
                    let mut list = Vec::new();
                    for i in 0..rows {
                        let id_str = CStr::from_ptr(PQgetvalue(res, i, 0)).to_str().unwrap_or("0");
                        let p_txn = CStr::from_ptr(PQgetvalue(res, i, 1)).to_str().unwrap_or("");
                        let email = CStr::from_ptr(PQgetvalue(res, i, 2)).to_str().unwrap_or("");
                        let key = CStr::from_ptr(PQgetvalue(res, i, 3)).to_str().unwrap_or("");
                        let status = CStr::from_ptr(PQgetvalue(res, i, 4)).to_str().unwrap_or("");
                        let hw_val = PQgetvalue(res, i, 5);
                        let hw = if !hw_val.is_null() && *hw_val != 0 {
                            Some(CStr::from_ptr(hw_val).to_str().unwrap_or("").to_string())
                        } else {
                            None
                        };
                        let tier = CStr::from_ptr(PQgetvalue(res, i, 6)).to_str().unwrap_or("pro");
                        list.push(LicenseRecord {
                            id: id_str.parse().unwrap_or(0),
                            paddle_transaction_id: p_txn.to_string(),
                            customer_email: email.to_string(),
                            license_key: key.to_string(),
                            status: status.to_string(),
                            hardware_fingerprint: hw,
                            tier: tier.to_string(),
                            created_at: 0,
                            activated_at: None,
                        });
                    }
                    PQclear(res);
                    return list;
                }
                PQclear(res);
            }
        }

        // Fallback to in-memory ledger
        let mem = self.in_memory_fallback.lock().unwrap();
        mem.values()
            .filter(|r| r.paddle_transaction_id == txn_id)
            .cloned()
            .collect()
    }

    fn insert_license(&self, txn_id: &str, email: &str, key: &str, tier: &str) -> bool {
        let lock = self.conn.lock().unwrap();
        if let Some(conn) = *lock {
            let query = CString::new(
                "INSERT INTO ostryx_licenses (paddle_transaction_id, customer_email, license_key, status, tier) \
                 VALUES ($1, $2, $3, 'issued', $4) ON CONFLICT (license_key) DO NOTHING"
            ).unwrap();
            let c_txn = CString::new(txn_id).unwrap();
            let c_email = CString::new(email).unwrap();
            let c_key = CString::new(key).unwrap();
            let c_tier = CString::new(tier).unwrap();
            let param_values = [c_txn.as_ptr(), c_email.as_ptr(), c_key.as_ptr(), c_tier.as_ptr()];
            unsafe {
                let res = PQexecParams(
                    conn,
                    query.as_ptr(),
                    4,
                    ptr::null(),
                    param_values.as_ptr(),
                    ptr::null(),
                    ptr::null(),
                    0,
                );
                let st = PQresultStatus(res);
                PQclear(res);
                if st == PGRES_COMMAND_OK {
                    return true;
                }
            }
        }

        let mut mem = self.in_memory_fallback.lock().unwrap();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let rec = LicenseRecord {
            id: (mem.len() + 1) as i64,
            paddle_transaction_id: txn_id.to_string(),
            customer_email: email.to_string(),
            license_key: key.to_string(),
            status: "issued".to_string(),
            hardware_fingerprint: None,
            tier: tier.to_string(),
            created_at: now,
            activated_at: None,
        };
        mem.insert(key.to_string(), rec);
        true
    }

    fn get_license_by_key(&self, key: &str) -> Option<LicenseRecord> {
        let lock = self.conn.lock().unwrap();
        if let Some(conn) = *lock {
            let query = CString::new(
                "SELECT id, paddle_transaction_id, customer_email, license_key, status, hardware_fingerprint, tier \
                 FROM ostryx_licenses WHERE license_key = $1"
            ).unwrap();
            let c_key = CString::new(key).unwrap();
            let param_values = [c_key.as_ptr()];
            unsafe {
                let res = PQexecParams(
                    conn,
                    query.as_ptr(),
                    1,
                    ptr::null(),
                    param_values.as_ptr(),
                    ptr::null(),
                    ptr::null(),
                    0,
                );
                if PQresultStatus(res) == PGRES_TUPLES_OK && PQntuples(res) > 0 {
                    let id_str = CStr::from_ptr(PQgetvalue(res, 0, 0)).to_str().unwrap_or("0");
                    let p_txn = CStr::from_ptr(PQgetvalue(res, 0, 1)).to_str().unwrap_or("");
                    let email = CStr::from_ptr(PQgetvalue(res, 0, 2)).to_str().unwrap_or("");
                    let key_str = CStr::from_ptr(PQgetvalue(res, 0, 3)).to_str().unwrap_or("");
                    let status = CStr::from_ptr(PQgetvalue(res, 0, 4)).to_str().unwrap_or("");
                    let hw_val = PQgetvalue(res, 0, 5);
                    let hw = if !hw_val.is_null() && *hw_val != 0 {
                        Some(CStr::from_ptr(hw_val).to_str().unwrap_or("").to_string())
                    } else {
                        None
                    };
                    let tier = CStr::from_ptr(PQgetvalue(res, 0, 6)).to_str().unwrap_or("pro");
                    PQclear(res);
                    return Some(LicenseRecord {
                        id: id_str.parse().unwrap_or(0),
                        paddle_transaction_id: p_txn.to_string(),
                        customer_email: email.to_string(),
                        license_key: key_str.to_string(),
                        status: status.to_string(),
                        hardware_fingerprint: hw,
                        tier: tier.to_string(),
                        created_at: 0,
                        activated_at: None,
                    });
                }
                PQclear(res);
            }
        }

        let mem = self.in_memory_fallback.lock().unwrap();
        mem.get(key).cloned()
    }

    fn activate_license(&self, key: &str, hw_id: &str) -> bool {
        let lock = self.conn.lock().unwrap();
        if let Some(conn) = *lock {
            let query = CString::new(
                "UPDATE ostryx_licenses SET hardware_fingerprint = $1, status = 'active', activated_at = NOW(), updated_at = NOW() \
                 WHERE license_key = $2"
            ).unwrap();
            let c_hw = CString::new(hw_id).unwrap();
            let c_key = CString::new(key).unwrap();
            let param_values = [c_hw.as_ptr(), c_key.as_ptr()];
            unsafe {
                let res = PQexecParams(
                    conn,
                    query.as_ptr(),
                    2,
                    ptr::null(),
                    param_values.as_ptr(),
                    ptr::null(),
                    ptr::null(),
                    0,
                );
                let st = PQresultStatus(res);
                PQclear(res);
                if st == PGRES_COMMAND_OK {
                    return true;
                }
            }
        }

        let mut mem = self.in_memory_fallback.lock().unwrap();
        if let Some(rec) = mem.get_mut(key) {
            rec.hardware_fingerprint = Some(hw_id.to_string());
            rec.status = "active".to_string();
            rec.activated_at = Some(
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_secs(),
            );
            return true;
        }
        false
    }
}

// --- JWT Claims & Generation (Asymmetric EdDSA / Ed25519) ---
#[derive(Serialize)]
struct JwtHeader {
    alg: &'static str,
    typ: &'static str,
}

#[derive(Serialize, Deserialize)]
struct JwtClaims {
    iss: String,
    sub: String,
    lic: String,
    hw: String,
    tier: String,
    modules: Vec<String>,
    iat: u64,
    exp: u64,
}

fn create_signed_jwt(private_key_bytes: &[u8; 32], claims: &JwtClaims) -> Result<String, String> {
    let header = JwtHeader {
        alg: "EdDSA",
        typ: "JWT",
    };
    let header_json = serde_json::to_string(&header).map_err(|e| e.to_string())?;
    let claims_json = serde_json::to_string(claims).map_err(|e| e.to_string())?;

    let header_b64 = base64_url_encode(header_json.as_bytes());
    let claims_b64 = base64_url_encode(claims_json.as_bytes());

    let signing_input = format!("{}.{}", header_b64, claims_b64);
    let signature = ed25519_sign(private_key_bytes, signing_input.as_bytes())
        .ok_or_else(|| "Ed25519 cryptographic signing failed".to_string())?;
    let signature_b64 = base64_url_encode(&signature);

    Ok(format!("{}.{}", signing_input, signature_b64))
}

// --- Request / Response Models ---
#[derive(Deserialize)]
struct ActivationRequest {
    license_key: String,
    hardware_fingerprint: String,
}

#[derive(Serialize)]
struct ActivationResponse {
    success: bool,
    token: String,
    status: String,
    tier: String,
    hardware_fingerprint: String,
    message: String,
}

fn send_response(mut stream: TcpStream, status: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        status,
        body.len(),
        body
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

fn load_env_file(path: &Path) {
    if let Ok(content) = fs::read_to_string(path) {
        let mut lines = content.lines().peekable();
        while let Some(line) = lines.next() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                let key = k.trim();
                let mut val = v.trim().to_string();
                if val.starts_with("\"\"\"") {
                    if val.len() > 3 && val[3..].ends_with("\"\"\"") {
                        val = val[3..val.len() - 3].to_string();
                    } else {
                        val = val[3..].to_string();
                        while let Some(next_line) = lines.next() {
                            if let Some(pos) = next_line.find("\"\"\"") {
                                val.push('\n');
                                val.push_str(&next_line[..pos]);
                                break;
                            } else {
                                val.push('\n');
                                val.push_str(next_line);
                            }
                        }
                    }
                } else {
                    val = val.trim_matches('"').trim_matches('\'').to_string();
                }
                if env::var(key).is_err() {
                    env::set_var(key, val.trim());
                }
            }
        }
    }
}

fn handle_connection(
    mut stream: TcpStream,
    db: &DbPool,
    webhook_secret: &str,
    ed25519_private_key: &[u8; 32],
) {
    let mut buffer = [0u8; 65536];
    let Ok(bytes_read) = stream.read(&mut buffer) else {
        return;
    };
    if bytes_read == 0 {
        return;
    }

    let request_str = String::from_utf8_lossy(&buffer[..bytes_read]);
    let mut lines = request_str.split("\r\n");
    let req_line = lines.next().unwrap_or("");
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    let mut headers = HashMap::new();
    for line in lines.by_ref() {
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }

    let content_len: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);

    let body_marker = b"\r\n\r\n";
    let body_offset = buffer[..bytes_read]
        .windows(4)
        .position(|window| window == body_marker)
        .map(|idx| idx + 4)
        .unwrap_or(bytes_read);

    let mut body_bytes = buffer[body_offset..bytes_read].to_vec();
    while content_len > 0 && body_bytes.len() < content_len {
        let mut more = [0u8; 8192];
        if let Ok(n) = stream.read(&mut more) {
            if n == 0 {
                break;
            }
            body_bytes.extend_from_slice(&more[..n]);
        } else {
            break;
        }
    }
    if content_len > 0 && body_bytes.len() > content_len {
        body_bytes.truncate(content_len);
    }
    let body_str = String::from_utf8_lossy(&body_bytes);

    // Route: GET /pricing or GET /
    if method == "GET" && (path == "/pricing" || path == "/" || path == "/index.html") {
        let static_paths = [
            Path::new("server/static/pricing.html"),
            Path::new("static/pricing.html"),
            Path::new("/home/corysimenson/.gemini/antigravity/scratch/loadstone/server/static/pricing.html"),
        ];
        for sp in &static_paths {
            if let Ok(html) = fs::read_to_string(sp) {
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    html.len(),
                    html
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
                return;
            }
        }
    }

    // Route: GET /health
    if method == "GET" && path == "/health" {
        send_response(stream, "200 OK", "{\"status\":\"healthy\",\"service\":\"ostryx-licensing-service\",\"crypto\":\"Ed25519 (EdDSA)\"}");
        return;
    }

    // Route: POST /webhooks/paddle
    if method == "POST" && path == "/webhooks/paddle" {
        let Some(sig_header) = headers.get("paddle-signature") else {
            send_response(stream, "401 Unauthorized", "{\"error\":\"Missing Paddle-Signature header\"}");
            return;
        };

        // Extract ts and h1 from ts=...;h1=...
        let mut ts_val = "";
        let mut h1_val = "";
        for part in sig_header.split(';') {
            let part = part.trim();
            if let Some(val) = part.strip_prefix("ts=") {
                ts_val = val;
            } else if let Some(val) = part.strip_prefix("h1=") {
                h1_val = val;
            }
        }

        if ts_val.is_empty() || h1_val.is_empty() {
            send_response(stream, "401 Unauthorized", "{\"error\":\"Malformed Paddle-Signature header\"}");
            return;
        }

        // Compute HMAC-SHA256 of ts:raw_request_body
        let to_sign = format!("{}:{}", ts_val, body_str);
        let expected_hmac = hmac_sha256(webhook_secret.as_bytes(), to_sign.as_bytes());
        let expected_hex: String = expected_hmac.iter().map(|b| format!("{:02x}", b)).collect();

        if !constant_time_compare(&expected_hex, h1_val) {
            println!(
                "[WEBHOOK] ⛔ Paddle HMAC signature verification FAILED!\n  ts={}\n  computed={}\n  received={}\n  body_len={}",
                ts_val, expected_hex, h1_val, body_bytes.len()
            );
            send_response(stream, "401 Unauthorized", "{\"error\":\"Invalid webhook HMAC signature\"}");
            return;
        }

        // Successfully verified Paddle Webhook signature!
        println!("[WEBHOOK] ✓ Paddle HMAC signature verified successfully for event.");

        // Parse Paddle event
        let Ok(json): Result<serde_json::Value, _> = serde_json::from_str(&body_str) else {
            send_response(stream, "400 Bad Request", "{\"error\":\"Invalid JSON body\"}");
            return;
        };

        let event_type = json.get("event_type").and_then(|v| v.as_str()).unwrap_or("");
        if event_type != "transaction.completed" {
            println!("[WEBHOOK] Ignored event_type: {} (listening strictly for transaction.completed)", event_type);
            send_response(stream, "200 OK", "{\"status\":\"ignored_non_completion_event\"}");
            return;
        }

        let data = json.get("data").unwrap_or(&serde_json::Value::Null);
        let txn_id = data.get("id").and_then(|v| v.as_str()).unwrap_or("unknown_txn");

        // "Never trust the custom_data object for quantity to prevent client-side manipulation."
        // Read purchased quantity strictly from items[0].quantity (or sum of items):
        let quantity: u64 = if let Some(items) = data.get("items").and_then(|v| v.as_array()) {
            items
                .iter()
                .filter_map(|it| it.get("quantity").and_then(|q| q.as_u64()))
                .sum()
        } else {
            1
        };
        let quantity = if quantity == 0 { 1 } else { quantity };

        let customer_email = data
            .get("customer")
            .and_then(|c| c.get("email"))
            .and_then(|e| e.as_str())
            .or_else(|| {
                data.get("billing_details")
                    .and_then(|b| b.get("email_address"))
                    .and_then(|e| e.as_str())
            })
            .unwrap_or("customer@ostryx.local");

        println!(
            "[WEBHOOK] Processing transaction.completed: TxnID={}, Email={}, Quantity={}",
            txn_id, customer_email, quantity
        );

        // Check idempotency
        let existing = db.get_licenses_by_txn(txn_id);
        if !existing.is_empty() {
            println!("[WEBHOOK] Idempotent hit: {} license(s) already generated for transaction {}", existing.len(), txn_id);
            let keys: Vec<String> = existing.into_iter().map(|r| r.license_key).collect();
            let out_body = serde_json::json!({
                "status": "success",
                "idempotent": true,
                "paddle_transaction_id": txn_id,
                "quantity": keys.len(),
                "license_keys": keys
            });
            send_response(stream, "200 OK", &out_body.to_string());
            return;
        }

        // Generate N license keys
        let mut generated_keys = Vec::new();
        for _ in 0..quantity {
            let key = generate_secure_license_key();
            db.insert_license(txn_id, customer_email, &key, "pro");
            generated_keys.push(key);
        }

        println!("[WEBHOOK] Successfully issued {} license(s): {:?}", quantity, generated_keys);
        let out_body = serde_json::json!({
            "status": "success",
            "paddle_transaction_id": txn_id,
            "quantity": quantity,
            "license_keys": generated_keys
        });
        send_response(stream, "200 OK", &out_body.to_string());
        return;
    }

    // Route: POST /api/v1/activate
    if method == "POST" && path == "/api/v1/activate" {
        let Ok(req): Result<ActivationRequest, _> = serde_json::from_str(&body_str) else {
            send_response(stream, "400 Bad Request", "{\"error\":\"Invalid activation payload format. Expected {license_key, hardware_fingerprint}\"}");
            return;
        };

        let clean_key = req.license_key.trim().to_uppercase();
        let clean_hw = req.hardware_fingerprint.trim().to_string();

        if clean_key.is_empty() || clean_hw.is_empty() {
            send_response(stream, "400 Bad Request", "{\"error\":\"license_key and hardware_fingerprint cannot be empty.\"}");
            return;
        }

        let Some(record) = db.get_license_by_key(&clean_key) else {
            send_response(stream, "404 Not Found", "{\"error\":\"License key not found. Please verify your purchase confirmation.\"}");
            return;
        };

        if record.status == "revoked" {
            send_response(stream, "403 Forbidden", "{\"error\":\"This license key has been revoked. Contact support@ostryx.local.\"}");
            return;
        }

        // Node-locking validation:
        // 1. If hardware_fingerprint is NULL/empty in DB, bind incoming fingerprint to row
        // 2. If already populated, it MUST match the incoming fingerprint exactly
        if let Some(ref existing_hw) = record.hardware_fingerprint {
            if existing_hw != &clean_hw {
                println!(
                    "[ACTIVATION] ⛔ Node-lock mismatch for key {}: registered to {}, incoming is {}",
                    clean_key, existing_hw, clean_hw
                );
                send_response(stream, "409 Conflict", "{\"error\":\"License is node-locked to another machine. Transfer licenses at ostryx.local/portal.\"}");
                return;
            }
        } else {
            db.activate_license(&clean_key, &clean_hw);
            println!("[ACTIVATION] ✓ Bound new node-locked hardware {} to key {}", clean_hw, clean_key);
        }

        // Generate signed JWT fulfillment token using asymmetric Ed25519 (EdDSA)
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let claims = JwtClaims {
            iss: "ostryx-licensing-service".to_string(),
            sub: record.customer_email.clone(),
            lic: clean_key.clone(),
            hw: clean_hw.clone(),
            tier: record.tier.clone(),
            modules: vec![
                "auto_patcher".to_string(),
                "crash_doctor".to_string(),
                "vfs_overlayfs".to_string(),
                "unlimited_plugins".to_string(),
                "7_point_verifier".to_string(),
                "loverslab_stack_shield".to_string(),
            ],
            iat: now,
            exp: now + (10 * 365 * 86400), // 10 Year Lifetime Pro License
        };

        let token = match create_signed_jwt(ed25519_private_key, &claims) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("[ACTIVATION] Cryptographic error creating Ed25519 JWT: {}", e);
                send_response(stream, "500 Internal Server Error", "{\"error\":\"Failed to issue cryptographic activation token.\"}");
                return;
            }
        };

        let resp_payload = ActivationResponse {
            success: true,
            token,
            status: "active".to_string(),
            tier: record.tier,
            hardware_fingerprint: clean_hw,
            message: "Ostryx Lodestone Pro successfully activated and node-locked!".to_string(),
        };

        let resp_json = serde_json::to_string(&resp_payload).unwrap();
        send_response(stream, "200 OK", &resp_json);
        return;
    }

    // Default 404
    send_response(stream, "404 Not Found", "{\"error\":\"Endpoint not found\"}");
}

fn main() -> std::io::Result<()> {
    // Load .env
    let env_path = Path::new(".env");
    if env_path.exists() {
        load_env_file(env_path);
    } else {
        load_env_file(Path::new("server/.env"));
    }

    let port: u16 = env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8085);
    let db_url = env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://ostryx_user:local_dev_pass@localhost:5432/ostryx_licensing".to_string());
    let webhook_secret = env::var("PADDLE_WEBHOOK_SECRET")
        .unwrap_or_else(|_| "ntfset_01m61ag8h447kr5sn2mx4adnmr".to_string());
    
    // Asymmetric Ed25519 Private Key loaded from .env (Supports both PEM and raw Hex)
    let priv_key_str = env::var("JWT_SIGNING_SECRET_PEM")
        .or_else(|_| env::var("ED25519_PRIVATE_KEY"))
        .unwrap_or_else(|_| "fbb83ac024597ebbb5e5b9dad9a1f3661b72ad146a491501849b879dc1fcc859".to_string());
    
    let ed25519_private_key = parse_ed25519_private_key(&priv_key_str).expect(
        "Invalid Ed25519 Private Key: Must be valid PKCS#8 PEM or 64-character hex seed."
    );

    println!("================================================================================");
    println!(" OSTRYX LODESTONE LICENSING MICROSERVICE (Paddle Sandbox — Ed25519)");
    println!("================================================================================");
    println!("Listen Address  : 127.0.0.1:{}", port);
    println!("Database Target : {}", db_url);
    println!("Webhook Secret  : {}... (Configured)", &webhook_secret[..12.min(webhook_secret.len())]);
    println!("Crypto Algorithm: Ed25519 (EdDSA) Asymmetric Signing (Private Key Loaded)");
    println!("Endpoints       : POST /webhooks/paddle | POST /api/v1/activate | GET /health");
    println!("--------------------------------------------------------------------------------");

    let db = DbPool::new(&db_url);
    let listener = TcpListener::bind(format!("127.0.0.1:{}", port))?;
    println!("[SERVER] Microservice listening on http://127.0.0.1:{}", port);

    for stream in listener.incoming() {
        if let Ok(s) = stream {
            handle_connection(s, &db, &webhook_secret, &ed25519_private_key);
        }
    }

    Ok(())
}
