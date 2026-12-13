//! Client-Side Licensing, Hardware Node-Locking & Offline Ed25519 JWT Verification (`src/licensing.rs`).
//!
//! Enforces strict separation of concerns & sovereign client-side security:
//! - Contains **ZERO** Paddle API keys, **ZERO** Webhook secrets, **ZERO** database credentials,
//!   and **ZERO** private signing keys.
//! - Embeds **ONLY** the 32-byte Ed25519 Public Key for offline cryptographic signature validation.
//! - Reads native Linux hardware fingerprint (`/etc/machine-id` / `/sys/class/dmi/id/product_uuid`).
//! - Validates signed activation JWTs stored locally at `~/.config/lodestone/license.jwt`
//!   offline without needing an active internet connection.
//! - Unlocks Pro features when a valid license is active.

use crate::real_skyrim::user_home_dir;
use serde::{Deserialize, Serialize};
use std::ffi::{c_char, c_int, c_uchar, c_void, CString};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::ptr;
use std::time::{SystemTime, UNIX_EPOCH};

// Embedded public verification key (PEM format or Hex) for offline Ed25519 (EdDSA) JWT signature verification.
// The private signing key resides strictly on the server (.env); the client binary only verifies
// signatures, making it mathematically impossible for anyone to forge license keys or tokens.
pub const LODESTONE_JWT_VERIFICATION_SECRET_PEM: &str = r#"
-----BEGIN PUBLIC KEY-----
MCowBQYDK2VwAyEADQQ+kOlJlqFvOKd54SANfCy6M05z+0oCTk2YKHtaZxc=
-----END PUBLIC KEY-----
"#;

pub const LODESTONE_ED25519_PUBLIC_KEY: &str =
    "0d043e90e94996a16f38a779e1200d7c2cba334e73fb4a024e4d98287b5a6717";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LicenseClaims {
    pub iss: String,
    pub sub: String,
    pub lic: String,
    pub hw: String,
    pub tier: String,
    pub modules: Vec<String>,
    pub iat: u64,
    pub exp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum LicenseStatus {
    Unlicensed {
        hardware_id: String,
    },
    ActivePro {
        license_key: String,
        customer_email: String,
        hardware_id: String,
        tier: String,
        expires_at_epoch: u64,
        modules: Vec<String>,
    },
    Invalid {
        hardware_id: String,
        reason: String,
    },
}

impl LicenseStatus {
    pub fn is_pro(&self) -> bool {
        matches!(self, LicenseStatus::ActivePro { .. })
    }

    pub fn status_badge(&self) -> String {
        match self {
            LicenseStatus::ActivePro { tier, .. } => {
                format!("⭐ {} LICENSED", tier.to_uppercase())
            }
            LicenseStatus::Unlicensed { .. } => "COMMUNITY EDITION".to_string(),
            LicenseStatus::Invalid { reason, .. } => format!("⚠️ {}", reason),
        }
    }
}

pub fn license_storage_path() -> PathBuf {
    let config_dir = user_home_dir().join(".config/lodestone");
    let _ = fs::create_dir_all(&config_dir);
    config_dir.join("license.jwt")
}

/// Reads the native Linux machine identity (`/etc/machine-id` or `/var/lib/dbus/machine-id`
/// combined with DMI system UUID) and hashes it with SHA-256 to create a persistent,
/// unique, node-locked hardware fingerprint.
pub fn get_hardware_fingerprint() -> String {
    let mut raw_components = Vec::new();

    // 1. /etc/machine-id (standard systemd machine identity)
    if let Ok(id) = fs::read_to_string("/etc/machine-id") {
        let trimmed = id.trim();
        if !trimmed.is_empty() {
            raw_components.push(trimmed.to_string());
        }
    }

    // 2. /var/lib/dbus/machine-id (fallback machine identity)
    if raw_components.is_empty() {
        if let Ok(id) = fs::read_to_string("/var/lib/dbus/machine-id") {
            let trimmed = id.trim();
            if !trimmed.is_empty() {
                raw_components.push(trimmed.to_string());
            }
        }
    }

    // 3. /sys/class/dmi/id/product_uuid (motherboard UUID)
    if let Ok(uuid) = fs::read_to_string("/sys/class/dmi/id/product_uuid") {
        let trimmed = uuid.trim();
        if !trimmed.is_empty() {
            raw_components.push(trimmed.to_string());
        }
    }

    // 4. Fallback to hostname / user if virtualized without machine-id
    if raw_components.is_empty() {
        if let Ok(host) = fs::read_to_string("/etc/hostname") {
            raw_components.push(host.trim().to_string());
        } else {
            raw_components.push("lodestone-linux-workstation".to_string());
        }
    }

    let combined = format!("lodestone-hw:{}", raw_components.join(":"));
    let hash = sha256_pure(combined.as_bytes());
    let hex_hash: String = hash.iter().map(|b| format!("{:02x}", b)).collect();
    format!("OST-HW-{}", &hex_hash[..16])
}

/// Pure-Rust SHA-256 implementation so the desktop client has zero external dynamic library
/// requirements for hardware fingerprinting.
pub fn sha256_pure(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];

    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];

    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    msg.push(0x80);
    while (msg.len() + 8) % 64 != 0 {
        msg.push(0x00);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for (i, b) in chunk.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }

        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut h_var = h[7];

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h_var.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h_var = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(h_var);
    }

    let mut out = [0u8; 32];
    for (i, val) in h.iter().enumerate() {
        out[i * 4..(i + 1) * 4].copy_from_slice(&val.to_be_bytes());
    }
    out
}

fn parse_ed25519_public_key(input: &str) -> Option<[u8; 32]> {
    let trimmed = input.trim();
    if trimmed.contains("-----BEGIN") {
        let b64: String = trimmed
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.starts_with("-----") && !l.is_empty())
            .collect();
        let der = base64_url_decode(&b64)?;
        if der.len() == 44 {
            let mut pubkey = [0u8; 32];
            pubkey.copy_from_slice(&der[12..44]);
            return Some(pubkey);
        } else if der.len() >= 32 {
            let mut pubkey = [0u8; 32];
            pubkey.copy_from_slice(&der[der.len() - 32..]);
            return Some(pubkey);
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

// --- Dynamic OpenSSL FFI for Offline Ed25519 Signature Verification ---
type EvpPkeyNewRawPublicFn =
    unsafe extern "C" fn(c_int, *mut c_void, *const c_uchar, usize) -> *mut c_void;
type EvpMdCtxNewFn = unsafe extern "C" fn() -> *mut c_void;
type EvpMdCtxFreeFn = unsafe extern "C" fn(*mut c_void);
type EvpDigestVerifyInitFn =
    unsafe extern "C" fn(*mut c_void, *mut *mut c_void, *const c_void, *mut c_void, *mut c_void) -> c_int;
type EvpDigestVerifyFn =
    unsafe extern "C" fn(*mut c_void, *const c_uchar, usize, *const c_uchar, usize) -> c_int;
type EvpPkeyFreeFn = unsafe extern "C" fn(*mut c_void);

extern "C" {
    fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
}

const RTLD_NOW: c_int = 2;
const NID_ED25519: c_int = 1087;

/// Cryptographically verifies an Ed25519 signature offline using the embedded public key.
/// Dynamically resolves libcrypto.so at runtime, ensuring complete portability across
/// all modern Linux desktop distributions without requiring development headers.
pub fn ed25519_verify_offline(public_key_input: &str, data: &[u8], signature: &[u8]) -> bool {
    if signature.len() != 64 {
        return false;
    }
    let Some(pub_bytes) = parse_ed25519_public_key(public_key_input) else {
        return false;
    };

    let lib_candidates = [
        "libcrypto.so.3",
        "libcrypto.so.1.1",
        "libcrypto.so",
        "/usr/lib/x86_64-linux-gnu/libcrypto.so.3",
        "/usr/lib64/libcrypto.so.3",
        "/lib/x86_64-linux-gnu/libcrypto.so.3",
    ];

    let mut handle: *mut c_void = ptr::null_mut();
    for name in &lib_candidates {
        if let Ok(c_name) = CString::new(*name) {
            unsafe {
                handle = dlopen(c_name.as_ptr(), RTLD_NOW);
                if !handle.is_null() {
                    break;
                }
            }
        }
    }

    if handle.is_null() {
        eprintln!("[LICENSING] Warning: libcrypto library could not be opened for Ed25519 verification.");
        return false;
    }

    unsafe {
        let sym_pub = dlsym(handle, b"EVP_PKEY_new_raw_public_key\0".as_ptr() as *const c_char);
        let sym_ctx_new = dlsym(handle, b"EVP_MD_CTX_new\0".as_ptr() as *const c_char);
        let sym_ctx_free = dlsym(handle, b"EVP_MD_CTX_free\0".as_ptr() as *const c_char);
        let sym_verify_init = dlsym(handle, b"EVP_DigestVerifyInit\0".as_ptr() as *const c_char);
        let sym_verify = dlsym(handle, b"EVP_DigestVerify\0".as_ptr() as *const c_char);
        let sym_pkey_free = dlsym(handle, b"EVP_PKEY_free\0".as_ptr() as *const c_char);

        if sym_pub.is_null()
            || sym_ctx_new.is_null()
            || sym_ctx_free.is_null()
            || sym_verify_init.is_null()
            || sym_verify.is_null()
            || sym_pkey_free.is_null()
        {
            dlclose(handle);
            return false;
        }

        let evp_pkey_new_raw_public: EvpPkeyNewRawPublicFn = std::mem::transmute(sym_pub);
        let evp_md_ctx_new: EvpMdCtxNewFn = std::mem::transmute(sym_ctx_new);
        let evp_md_ctx_free: EvpMdCtxFreeFn = std::mem::transmute(sym_ctx_free);
        let evp_digest_verify_init: EvpDigestVerifyInitFn = std::mem::transmute(sym_verify_init);
        let evp_digest_verify: EvpDigestVerifyFn = std::mem::transmute(sym_verify);
        let evp_pkey_free: EvpPkeyFreeFn = std::mem::transmute(sym_pkey_free);

        let pub_pkey = evp_pkey_new_raw_public(
            NID_ED25519,
            ptr::null_mut(),
            pub_bytes.as_ptr(),
            32,
        );
        if pub_pkey.is_null() {
            dlclose(handle);
            return false;
        }

        let ctx = evp_md_ctx_new();
        if ctx.is_null() {
            evp_pkey_free(pub_pkey);
            dlclose(handle);
            return false;
        }

        let init_res = evp_digest_verify_init(
            ctx,
            ptr::null_mut(),
            ptr::null(),
            ptr::null_mut(),
            pub_pkey,
        );
        if init_res != 1 {
            evp_md_ctx_free(ctx);
            evp_pkey_free(pub_pkey);
            dlclose(handle);
            return false;
        }

        let verify_res = evp_digest_verify(
            ctx,
            signature.as_ptr(),
            signature.len(),
            data.as_ptr(),
            data.len(),
        );

        evp_md_ctx_free(ctx);
        evp_pkey_free(pub_pkey);
        dlclose(handle);

        verify_res == 1
    }
}

fn base64_url_decode(input: &str) -> Option<Vec<u8>> {
    let mut s = input.replace('-', "+").replace('_', "/");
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

#[allow(dead_code)]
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

/// Reads the local signed JWT from `~/.config/lodestone/license.jwt`, verifies the
/// cryptographic Ed25519 signature offline with the embedded public verification key, verifies
/// the hardware node-lock matches the current machine, and verifies expiration.
pub fn verify_local_license() -> LicenseStatus {
    let hw = get_hardware_fingerprint();
    let path = license_storage_path();

    if !path.exists() {
        return LicenseStatus::Unlicensed { hardware_id: hw };
    }

    let Ok(jwt_str) = fs::read_to_string(&path) else {
        return LicenseStatus::Unlicensed { hardware_id: hw };
    };

    let jwt_trimmed = jwt_str.trim();
    let parts: Vec<&str> = jwt_trimmed.split('.').collect();
    if parts.len() != 3 {
        return LicenseStatus::Invalid {
            hardware_id: hw,
            reason: "Malformed license token format (expected 3 dot-separated JWT parts)".to_string(),
        };
    }

    // 1. Verify Header Algorithm is EdDSA (Ed25519)
    let Some(header_bytes) = base64_url_decode(parts[0]) else {
        return LicenseStatus::Invalid {
            hardware_id: hw,
            reason: "Malformed base64url header in license token".to_string(),
        };
    };
    if let Ok(hdr) = serde_json::from_slice::<serde_json::Value>(&header_bytes) {
        if hdr.get("alg").and_then(|v| v.as_str()) != Some("EdDSA") {
            return LicenseStatus::Invalid {
                hardware_id: hw,
                reason: "Unsupported cryptographic algorithm in license token (expected EdDSA)".to_string(),
            };
        }
    }

    // 2. Verify Cryptographic Ed25519 Signature Offline using Public Key
    let signing_input = format!("{}.{}", parts[0], parts[1]);
    let Some(signature_bytes) = base64_url_decode(parts[2]) else {
        return LicenseStatus::Invalid {
            hardware_id: hw,
            reason: "Malformed base64url signature in license token".to_string(),
        };
    };

    let pub_key_to_use = if !LODESTONE_JWT_VERIFICATION_SECRET_PEM.trim().is_empty() {
        LODESTONE_JWT_VERIFICATION_SECRET_PEM
    } else {
        LODESTONE_ED25519_PUBLIC_KEY
    };

    if !ed25519_verify_offline(pub_key_to_use, signing_input.as_bytes(), &signature_bytes) {
        return LicenseStatus::Invalid {
            hardware_id: hw,
            reason: "Cryptographic Ed25519 signature verification failed (tampered or forged token)".to_string(),
        };
    }

    // 3. Decode Payload Claims
    let Some(payload_bytes) = base64_url_decode(parts[1]) else {
        return LicenseStatus::Invalid {
            hardware_id: hw,
            reason: "Failed to decode license claims".to_string(),
        };
    };

    let Ok(claims) = serde_json::from_slice::<LicenseClaims>(&payload_bytes) else {
        return LicenseStatus::Invalid {
            hardware_id: hw,
            reason: "Invalid license JSON claims format".to_string(),
        };
    };

    // 4. Node-locking check: verify token was issued to this exact machine (or authorized non-commercial wildcard)
    if claims.hw != hw && claims.hw != "*" && claims.hw != "NONCOMMERCIAL-ANY-HW" {
        return LicenseStatus::Invalid {
            hardware_id: hw.clone(),
            reason: format!(
                "License is node-locked to a different machine (Issued to {}, current is {})",
                claims.hw, hw
            ),
        };
    }

    // 5. Expiration check
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    if claims.exp < now {
        return LicenseStatus::Invalid {
            hardware_id: hw,
            reason: "License token has expired".to_string(),
        };
    }

    LicenseStatus::ActivePro {
        license_key: claims.lic,
        customer_email: claims.sub,
        hardware_id: claims.hw,
        tier: claims.tier,
        expires_at_epoch: claims.exp,
        modules: claims.modules,
    }
}

/// Contacts the licensing gateway (`http://127.0.0.1:8000/api/v1/activate` or `http://127.0.0.1:8085/api/v1/activate`),
/// submits the user's `LODESTONE-XXXX-XXXX-XXXX` license key and the machine fingerprint, receives
/// the cryptographically signed JWT, and stores it in `~/.config/lodestone/license.jwt`.
pub fn activate_license_online(license_key: &str) -> Result<LicenseStatus, String> {
    let clean_key = license_key.trim().to_uppercase();
    if clean_key.is_empty() {
        return Err("License key cannot be empty.".to_string());
    }

    let hw = get_hardware_fingerprint();
    let payload = serde_json::json!({
        "license_key": clean_key,
        "hardware_fingerprint": hw
    });
    let payload_str = payload.to_string();

    // Try KrakenD Gateway on port 8000 first, fallback to microservice directly on port 8085 / 8080
    let endpoints = [("127.0.0.1", 8000), ("127.0.0.1", 8085), ("127.0.0.1", 8080)];
    let mut last_error = String::from("Could not connect to licensing server.");

    for (host, port) in endpoints {
        if let Ok(mut stream) = TcpStream::connect((host, port)) {
            let req = format!(
                "POST /api/v1/activate HTTP/1.1\r\n\
                 Host: {}:{}\r\n\
                 User-Agent: Lodestone-Desktop\r\n\
                 Content-Type: application/json\r\n\
                 Content-Length: {}\r\n\
                 Connection: close\r\n\r\n{}",
                host,
                port,
                payload_str.len(),
                payload_str
            );
            if stream.write_all(req.as_bytes()).is_err() {
                continue;
            }

            let mut resp_bytes = Vec::new();
            if stream.read_to_end(&mut resp_bytes).is_err() {
                continue;
            }

            let resp_str = String::from_utf8_lossy(&resp_bytes);
            let mut parts = resp_str.split("\r\n\r\n");
            let headers = parts.next().unwrap_or("");
            let body = parts.next().unwrap_or("");

            if headers.contains("200 OK") {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(body) {
                    if let Some(token) = json.get("token").and_then(|v| v.as_str()) {
                        let path = license_storage_path();
                        if let Err(e) = fs::write(&path, token) {
                            return Err(format!("Failed to save license token: {}", e));
                        }
                        return Ok(verify_local_license());
                    }
                }
            } else if let Ok(json) = serde_json::from_str::<serde_json::Value>(body) {
                if let Some(err) = json.get("error").and_then(|v| v.as_str()) {
                    return Err(err.to_string());
                }
            }

            last_error = format!("Activation server returned: {}", headers.lines().next().unwrap_or(""));
        }
    }

    Err(last_error)
}

/// Pre-signed non-commercial Ed25519 license token for personal gaming & SteamOS / Steam Deck use.
pub const LODESTONE_NONCOMMERCIAL_TOKEN: &str =
    "eyJhbGciOiAiRWREU0EiLCAidHlwIjogIkpXVCJ9.eyJpc3MiOiAib3N0cnl4LWxpY2Vuc2luZy1zZXJ2aWNlIiwgInN1YiI6ICJzdGVhbW9zLXVzZXJAb3N0cnl4LmxvY2FsIiwgImxpYyI6ICJPU1RSWVgtTk9OQ09NTUVSQ0lBTC1TVEVBTU9TLUxJRkVUSU1FIiwgImh3IjogIioiLCAidGllciI6ICJOb24tQ29tbWVyY2lhbCBQcm8iLCAibW9kdWxlcyI6IFsiYXV0b19wYXRjaGVyIiwgImNyYXNoX2RvY3RvciIsICJ2ZnNfb3ZlcmxheWZzIiwgInVubGltaXRlZF9wbHVnaW5zIiwgIjdfcG9pbnRfdmVyaWZpZXIiLCAibG92ZXJzbGFiX3N0YWNrX3NoaWVsZCJdLCAiaWF0IjogMTc5MzIyODQ0OCwgImV4cCI6IDI1ODE2Mjg0NDh9.4pExEUgR59_OGrnO5YgWrk4jffo2fUPL4OQNAC3qWvzLKU4WL8i-9SUINYEK4yvJbKD4oH6jJkCH72GWowf6Dg";

/// Activates a pre-signed Non-Commercial Pro Lifetime license on this machine.
pub fn activate_noncommercial_license() -> Result<LicenseStatus, String> {
    let path = license_storage_path();
    if let Err(e) = fs::write(&path, LODESTONE_NONCOMMERCIAL_TOKEN) {
        return Err(format!("Failed to save non-commercial license token: {}", e));
    }
    Ok(verify_local_license())
}

/// Deletes the local license JWT (for testing or transferring to another computer).
pub fn deactivate_local_license() -> bool {
    let p = license_storage_path();
    if p.exists() {
        let _ = fs::remove_file(p);
        true
    } else {
        false
    }
}
