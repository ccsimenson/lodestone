#!/usr/bin/env python3
import time
import hmac
import hashlib
import json
import urllib.request
import urllib.error
import subprocess
import os
import sys
import base64

SERVER_URL = "http://127.0.0.1:8085"
WEBHOOK_SECRET = "ntfset_01m61ag8h447kr5sn2mx4adnmr"
OSTRYX_ED25519_PUBLIC_KEY = "0d043e90e94996a16f38a779e1200d7c2cba334e73fb4a024e4d98287b5a6717"

def b64url_decode(s):
    s = s.replace('-', '+').replace('_', '/')
    while len(s) % 4 != 0:
        s += '='
    return base64.b64decode(s)

def test_pipeline():
    print("================================================================================")
    print(" TESTING OSTRYX LODESTONE PADDLE SANDBOX & ED25519 LICENSING PIPELINE")
    print("================================================================================")

    # 1. Test /health
    print("\n[Step 1] Checking /health endpoint...")
    req = urllib.request.Request(f"{SERVER_URL}/health")
    with urllib.request.urlopen(req) as resp:
        body = json.loads(resp.read().decode())
        print(f"  ✓ /health Status: {resp.status} - {body}")
        assert body.get("crypto") == "Ed25519 (EdDSA)"

    # 2. Test Invalid Paddle Signature (Security Test)
    print("\n[Step 2] Testing Paddle-Signature rejection on bad hash...")
    fake_body = json.dumps({"event_type": "transaction.completed"}).encode()
    bad_headers = {
        "Content-Type": "application/json",
        "Paddle-Signature": "ts=1700000000;h1=0000000000000000000000000000000000000000000000000000000000000000"
    }
    req_bad = urllib.request.Request(f"{SERVER_URL}/webhooks/paddle", data=fake_body, headers=bad_headers, method="POST")
    try:
        with urllib.request.urlopen(req_bad) as resp:
            print("  ❌ ERROR: Server accepted invalid signature!")
            sys.exit(1)
    except urllib.error.HTTPError as e:
        print(f"  ✓ Correctly rejected with HTTP {e.code} (Unauthorized): {e.read().decode().strip()}")

    # 3. Test Authentic Paddle transaction.completed Webhook
    print("\n[Step 3] Simulating Authentic Paddle transaction.completed Webhook...")
    ts = str(int(time.time()))
    payload_dict = {
        "event_id": "evt_01m61test_completed_001",
        "event_type": "transaction.completed",
        "occurred_at": "2026-10-28T13:30:00Z",
        "data": {
            "id": "txn_01m61paddle_sandbox_test_99",
            "customer_id": "ctm_01m61customer_test",
            "customer": {
                "email": "cory@ostryx.local",
                "name": "Cory Simenson"
            },
            "items": [
                {
                    "price_id": "pri_01m61pro_lifetime",
                    "quantity": 1
                }
            ],
            "custom_data": {
                "quantity": 999  # Manipulated quantity in custom_data must be ignored!
            }
        }
    }
    raw_body = json.dumps(payload_dict).encode("utf-8")
    to_sign = f"{ts}:{raw_body.decode('utf-8')}".encode("utf-8")
    h1 = hmac.new(WEBHOOK_SECRET.encode("utf-8"), to_sign, hashlib.sha256).hexdigest()

    auth_headers = {
        "Content-Type": "application/json",
        "Paddle-Signature": f"ts={ts};h1={h1}"
    }
    req_auth = urllib.request.Request(f"{SERVER_URL}/webhooks/paddle", data=raw_body, headers=auth_headers, method="POST")
    with urllib.request.urlopen(req_auth) as resp:
        resp_data = json.loads(resp.read().decode())
        print(f"  ✓ Webhook accepted with HTTP {resp.status}!")
        print(f"  ✓ Generated License Keys: {resp_data.get('license_keys')}")
        generated_key = resp_data["license_keys"][0]

    # 4. Test Idempotency (Sending identical transaction_id)
    print("\n[Step 4] Testing Webhook Idempotency (Resending same transaction)...")
    req_idempotent = urllib.request.Request(f"{SERVER_URL}/webhooks/paddle", data=raw_body, headers=auth_headers, method="POST")
    with urllib.request.urlopen(req_idempotent) as resp:
        resp_idem = json.loads(resp.read().decode())
        print(f"  ✓ Idempotency verified: idempotent={resp_idem.get('idempotent')} - Returned exact same key: {resp_idem.get('license_keys')}")
        assert resp_idem["license_keys"][0] == generated_key

    # 5. Test Activation Endpoint (/api/v1/activate)
    print("\n[Step 5] Testing Client Node-Locking & Activation (/api/v1/activate)...")
    hw_pc1 = "OST-HW-9988776655443322"
    act_payload = json.dumps({
        "license_key": generated_key,
        "hardware_fingerprint": hw_pc1
    }).encode("utf-8")
    req_act = urllib.request.Request(f"{SERVER_URL}/api/v1/activate", data=act_payload, headers={"Content-Type": "application/json"}, method="POST")
    with urllib.request.urlopen(req_act) as resp:
        act_resp = json.loads(resp.read().decode())
        print(f"  ✓ Activation HTTP {resp.status} - Status: {act_resp.get('status')}")
        jwt_token = act_resp["token"]
        print(f"  ✓ Cryptographic JWT Token Issued (first 40 chars): {jwt_token[:40]}...")

    # 6. Verify Asymmetric Ed25519 Cryptographic Signature
    print("\n[Step 6] Cryptographically Verifying Asymmetric Ed25519 (EdDSA) Signature...")
    parts = jwt_token.split(".")
    assert len(parts) == 3, "JWT must contain 3 parts: header.payload.signature"

    header_raw = json.loads(b64url_decode(parts[0]).decode())
    payload_raw = json.loads(b64url_decode(parts[1]).decode())
    signature_bytes = b64url_decode(parts[2])

    print(f"  ✓ JWT Header: {header_raw}")
    assert header_raw.get("alg") == "EdDSA", "Algorithm must be EdDSA"
    print(f"  ✓ JWT Payload: sub={payload_raw.get('sub')}, lic={payload_raw.get('lic')}, hw={payload_raw.get('hw')}, tier={payload_raw.get('tier')}")
    assert payload_raw.get("lic") == generated_key
    assert payload_raw.get("hw") == hw_pc1

    # Verify signature using public key
    from cryptography.hazmat.primitives.asymmetric import ed25519
    pub_key_obj = ed25519.Ed25519PublicKey.from_public_bytes(bytes.fromhex(OSTRYX_ED25519_PUBLIC_KEY))
    signing_input = f"{parts[0]}.{parts[1]}".encode("ascii")

    pub_key_obj.verify(signature_bytes, signing_input)
    print("  ✓ Cryptographic Ed25519 Signature Verified Successfully with Public Key!")

    # 7. Test Node-Lock Rejection (Attempting to activate on a second PC)
    print("\n[Step 7] Testing Node-Lock Rejection on unauthorized second machine...")
    hw_pc2 = "OST-HW-DIFFERENT_MACHINE_0000"
    act_pc2 = json.dumps({
        "license_key": generated_key,
        "hardware_fingerprint": hw_pc2
    }).encode("utf-8")
    req_pc2 = urllib.request.Request(f"{SERVER_URL}/api/v1/activate", data=act_pc2, headers={"Content-Type": "application/json"}, method="POST")
    try:
        with urllib.request.urlopen(req_pc2) as resp:
            print("  ❌ ERROR: Server allowed activation on mismatched hardware!")
            sys.exit(1)
    except urllib.error.HTTPError as e:
        print(f"  ✓ Node-lock correctly rejected with HTTP {e.code} (Conflict): {e.read().decode().strip()}")

    print("\n================================================================================")
    print(" ALL PADDLE SANDBOX & ASYMMETRIC ED25519 LICENSING TESTS PASSED!")
    print("================================================================================")

if __name__ == "__main__":
    test_pipeline()
