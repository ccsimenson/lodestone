# Ostryx Lodestone Licensing Microservice (Paddle Sandbox)

Lightweight Rust licensing microservice and KrakenD API gateway configuration for **Ostryx Lodestone Pro**.

## Architecture & Security Separation

- **Server-Side (`server/`)**: Contains the Paddle Webhook Listener, HMAC-SHA256 signature verification, PostgreSQL idempotent key persistence, and node-locked hardware activation endpoint.
- **Client-Side Desktop App (`src/licensing.rs`)**: Contains **ZERO** Paddle API keys, secrets, or database credentials. It only verifies cryptographically signed JWT tokens offline and communicates with the activation endpoint.

---

## 1. Environment Configuration (`server/.env`)

```env
PORT=8085
DATABASE_URL=postgres://lodestone_user:local_dev_pass@localhost:5432/lodestone_licensing
PADDLE_API_KEY=pdl_sdbx_apikey_YOUR_KEY_HERE
PADDLE_WEBHOOK_SECRET=ntfset_YOUR_WEBHOOK_SECRET_HERE
PADDLE_ENVIRONMENT=sandbox
JWT_SIGNING_SECRET=YOUR_JWT_SIGNING_SECRET_HERE
JWT_ISSUER=lodestone-licensing-service
```

---

## 2. PostgreSQL Database Setup

Run the migration script against your PostgreSQL instance:

```bash
psql -U ostryx_user -d ostryx_licensing -f schema.sql
```

The schema creates:
- `ostryx_licenses`: Enforces unique license keys and idempotent transaction mapping (`paddle_transaction_id`).
- `ostryx_license_events`: Audit trail for webhook deliveries and activation events.

---

## 3. KrakenD API Gateway Setup (`krakend.json`)

The KrakenD API gateway sits on port `8000` and forwards requests to the upstream Rust microservice on port `8085`:

- `POST /webhooks/paddle` ➔ `http://127.0.0.1:8085/webhooks/paddle`
- `POST /api/v1/activate` ➔ `http://127.0.0.1:8085/api/v1/activate`
- `GET /health` ➔ `http://127.0.0.1:8085/health`

Run KrakenD:

```bash
krakend run -c krakend.json
```

---

## 4. Paddle Dashboard Webhook Configuration

In your **Paddle Sandbox Dashboard** (`https://sandbox-vendors.paddle.com`):
1. Navigate to **Developer Tools** > **Notifications / Webhooks**.
2. Add a new Destination URL:
   `https://api.ostryx.local/webhooks/paddle` (or via your ngrok / tunnel URL for sandbox testing).
3. Under **Events**, select strictly:
   - `transaction.completed`
4. Confirm your Webhook Secret matches `ntfset_01m61ag8h447kr5sn2mx4adnmr`.

---

## 5. Automated Pipeline Test Suite

Run the end-to-end simulation test:

```bash
python3 test_paddle_pipeline.py
```

This verifies:
1. `GET /health` connectivity.
2. Immediate 401 Unauthorized rejection on forged / invalid HMAC signatures.
3. Successful generation of `OSTRYX-XXXX-XXXX-XXXX` license keys on authentic `transaction.completed` events.
4. Idempotent deduplication when the same transaction is delivered twice.
5. Node-locked hardware binding to the first activating machine.
6. Immediate 409 Conflict rejection when attempting to activate on an unauthorized second machine.

