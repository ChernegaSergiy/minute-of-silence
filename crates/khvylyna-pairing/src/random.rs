//! Cryptographic randomness for authenticated pairing.

use rand::{
    Rng, SeedableRng,
    rngs::{StdRng, SysRng},
};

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

impl rand_core::TryRng for SecureRng {
    type Error = core::convert::Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        Ok(self.0.next_u32())
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        Ok(self.0.next_u64())
    }

    fn try_fill_bytes(&mut self, destination: &mut [u8]) -> Result<(), Self::Error> {
        self.0.fill_bytes(destination);

        Ok(())
    }
}

impl rand_core::TryCryptoRng for SecureRng {}
