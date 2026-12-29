//! Checks that a file is what we published: its hash, and signatures made with our key.

use windows::Win32::Security::Cryptography::{
    BCRYPT_ECCPUBLIC_BLOB, BCRYPT_ECDSA_P256_ALG_HANDLE, BCRYPT_ECDSA_PUBLIC_P256_MAGIC,
    BCRYPT_FLAGS, BCRYPT_KEY_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptDestroyKey, BCryptHash,
    BCryptImportKeyPair, BCryptVerifySignature,
};
use windows::core::Result;

pub fn sha256(data: &[u8]) -> Result<[u8; 32]> {
    let mut hash = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash) }.ok()?;
    Ok(hash)
}

/// Checks an ECDSA signature (P-256 with SHA-256) of `data`. The key is X and Y, the signature R
/// and S. An error means it's not valid, or that the key isn't.
pub fn verify(key: &[u8; 64], data: &[u8], signature: &[u8; 64]) -> Result<()> {
    let hash = sha256(data)?;
    // A `BCRYPT_ECCKEY_BLOB`, then the key.
    let mut blob = Vec::with_capacity(72);
    blob.extend(BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes());
    blob.extend(32u32.to_le_bytes());
    blob.extend(key);
    let mut handle = BCRYPT_KEY_HANDLE::default();
    unsafe {
        BCryptImportKeyPair(
            BCRYPT_ECDSA_P256_ALG_HANDLE,
            None,
            BCRYPT_ECCPUBLIC_BLOB,
            &mut handle,
            &blob,
            0,
        )
        .ok()?;
        let result = BCryptVerifySignature(handle, None, &hash, signature, BCRYPT_FLAGS(0)).ok();
        let _ = BCryptDestroyKey(handle);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes() {
        // From the standard (FIPS 180-2).
        assert_eq!(sha256(b"abc").unwrap()[..4], [0xba, 0x78, 0x16, 0xbf]);
    }

    #[test]
    fn an_invalid_key_is_refused() {
        assert!(verify(&[0; 64], b"x", &[0; 64]).is_err());
        assert!(verify(&[1; 64], b"x", &[1; 64]).is_err());
    }
}
