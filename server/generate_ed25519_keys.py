#!/usr/bin/env python3
"""
Generate Ed25519 Keypair for Ostryx Lodestone Asymmetric Licensing Pipeline.

Outputs:
1. ED25519_PRIVATE_KEY_HEX: Store in server/.env (NEVER commit or share with client!)
2. OSTRYX_ED25519_PUBLIC_KEY: Hardcode in src/licensing.rs for offline client verification.
"""

import os
import sys

def generate_keypair():
    try:
        from cryptography.hazmat.primitives.asymmetric import ed25519
        from cryptography.hazmat.primitives import serialization

        priv = ed25519.Ed25519PrivateKey.generate()
        pub = priv.public_key()

        priv_bytes = priv.private_bytes(
            encoding=serialization.Encoding.Raw,
            format=serialization.PrivateFormat.Raw,
            encryption_algorithm=serialization.NoEncryption(),
        )
        pub_bytes = pub.public_bytes(
            encoding=serialization.Encoding.Raw,
            format=serialization.PublicFormat.Raw,
        )
        return priv_bytes.hex(), pub_bytes.hex()
    except ImportError:
        pass

    # Fallback via ctypes & libcrypto
    import ctypes
    for soname in ["libcrypto.so.3", "libcrypto.so.1.1", "libcrypto.so"]:
        try:
            lib = ctypes.CDLL(soname)
            # Generate 32 bytes seed
            seed = os.urandom(32)
            NID_ED25519 = 1087
            pkey = lib.EVP_PKEY_new_raw_private_key(NID_ED25519, None, seed, 32)
            if not pkey:
                continue
            pub_buf = ctypes.create_string_buffer(32)
            pub_len = ctypes.c_size_t(32)
            lib.EVP_PKEY_get_raw_public_key(pkey, pub_buf, ctypes.byref(pub_len))
            lib.EVP_PKEY_free(pkey)
            return seed.hex(), pub_buf.raw[:pub_len.value].hex()
        except Exception:
            continue

    raise RuntimeError("Neither python-cryptography nor libcrypto found to generate Ed25519 keys.")

if __name__ == "__main__":
    priv_hex, pub_hex = generate_keypair()
    print("=" * 70)
    print("OSTRYX LODESTONE ED25519 ASYMMETRIC KEYPAIR GENERATOR")
    print("=" * 70)
    print("\n[1] ADD THIS LINE TO YOUR server/.env FILE:")
    print(f"ED25519_PRIVATE_KEY={priv_hex}")
    print("\n[2] HARDCODE THIS CONSTANT IN src/licensing.rs (CLIENT-SIDE):")
    print(f'pub const OSTRYX_ED25519_PUBLIC_KEY: &str = "{pub_hex}";')
    print("\n" + "=" * 70)
    print("SECURITY NOTICE:")
    print("- Keep ED25519_PRIVATE_KEY strictly on the server / KrakenD backend.")
    print("- The desktop client binary only receives the public key, preventing")
    print("  any forged license generation or reverse-engineering tampering.")
    print("=" * 70)

