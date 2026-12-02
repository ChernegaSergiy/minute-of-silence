//! Compatibility with the rand_core 0.6 traits required by CPace.

use rand::{
    Rng, SeedableRng,
    rngs::{StdRng, SysRng},
};
use rand_core::{CryptoRng, RngCore};

/// Cryptographic generator seeded from the operating system using rand 0.10.
pub struct SecureRng(StdRng);

impl SecureRng {
    /// Seeds a fresh generator, returning an error if system entropy is unavailable.
    pub fn new() -> Result<Self, crate::ProtocolError> {
        StdRng::try_from_rng(&mut SysRng)
            .map(Self)
            .map_err(|_| crate::ProtocolError::ChannelFailed)
    }
}

impl RngCore for SecureRng {
    fn next_u32(&mut self) -> u32 {
        self.0.next_u32()
    }

    fn next_u64(&mut self) -> u64 {
        self.0.next_u64()
    }

    fn fill_bytes(&mut self, destination: &mut [u8]) {
        self.0.fill_bytes(destination);
    }

    fn try_fill_bytes(&mut self, destination: &mut [u8]) -> Result<(), rand_core::Error> {
        self.fill_bytes(destination);
        Ok(())
    }
}

impl CryptoRng for SecureRng {}
