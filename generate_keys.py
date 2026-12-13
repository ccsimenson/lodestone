import os
try:
    from cryptography.hazmat.primitives.asymmetric import ed25519
    from cryptography.hazmat.primitives import serialization
except ImportError:
    print("Please install the cryptography package: pip install cryptography")
    exit(1)

# Generate a new Ed25519 private key
private_key = ed25519.Ed25519PrivateKey.generate()
public_key = private_key.public_key()

# Serialize the private key to PEM format
private_pem = private_key.private_bytes(
    encoding=serialization.Encoding.PEM,
    format=serialization.PrivateFormat.PKCS8,
    encryption_algorithm=serialization.NoEncryption()
).decode('utf-8')

# Serialize the public key to PEM format
public_pem = public_key.public_bytes(
    encoding=serialization.Encoding.PEM,
    format=serialization.PublicFormat.SubjectPublicKeyInfo
).decode('utf-8')

print("=== SERVER: ADD THIS TO YOUR .ENV FILE ===")
print("JWT_SIGNING_SECRET_PEM=\"\"\"")
print(private_pem.strip())
print("\"\"\"\n")

print("=== CLIENT: HARDCODE THIS IN src/licensing.rs ===")
print("pub const OSTRYX_JWT_VERIFICATION_SECRET_PEM: &str = r#\"")
print(public_pem.strip())
print("\"#;")

