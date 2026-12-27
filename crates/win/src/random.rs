use windows::Win32::Security::Cryptography::ProcessPrng;

/// 128 random bits, good enough to be unique across every PC.
pub fn random_u128() -> u128 {
    let mut bytes = [0; 16];
    // Documented to always succeed.
    let _ = unsafe { ProcessPrng(&mut bytes) };
    u128::from_ne_bytes(bytes)
}
