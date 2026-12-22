//! SHA-256 and Ed25519. `ring` is C code a browser build cannot count on compiling (Apple's
//! clang has no WebAssembly target), and the browser version cannot sign or check files, so
//! there the functions only report that they cannot.

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};

    pub struct Hasher(ring::digest::Context);

    impl Hasher {
        pub fn new() -> Self {
            Self(ring::digest::Context::new(&ring::digest::SHA256))
        }
        pub fn update(&mut self, data: &[u8]) {
            self.0.update(data);
        }
        pub fn finish(self) -> Vec<u8> {
            self.0.finish().as_ref().to_vec()
        }
    }

    pub struct Keys(Ed25519KeyPair);

    impl Keys {
        pub fn from_seed(seed: &[u8; 32]) -> Option<Self> {
            Ed25519KeyPair::from_seed_unchecked(seed).ok().map(Self)
        }
        pub fn public_key(&self) -> [u8; 32] {
            let mut out = [0; 32];
            out.copy_from_slice(self.0.public_key().as_ref());
            out
        }
        pub fn sign(&self, message: &[u8]) -> Vec<u8> {
            self.0.sign(message).as_ref().to_vec()
        }
    }

    pub fn verify(public_key: &[u8; 32], message: &[u8], signature: &[u8]) -> bool {
        UnparsedPublicKey::new(&ED25519, public_key)
            .verify(message, signature)
            .is_ok()
    }

    pub fn random(out: &mut [u8]) -> bool {
        ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), out).is_ok()
    }
}

#[cfg(target_arch = "wasm32")]
mod browser {
    pub struct Hasher;

    impl Hasher {
        pub fn new() -> Self {
            Self
        }
        pub fn update(&mut self, _data: &[u8]) {}
        pub fn finish(self) -> Vec<u8> {
            vec![0; 32]
        }
    }

    pub struct Keys;

    impl Keys {
        pub fn from_seed(_seed: &[u8; 32]) -> Option<Self> {
            None
        }
        pub fn public_key(&self) -> [u8; 32] {
            [0; 32]
        }
        pub fn sign(&self, _message: &[u8]) -> Vec<u8> {
            Vec::new()
        }
    }

    pub fn verify(_public_key: &[u8; 32], _message: &[u8], _signature: &[u8]) -> bool {
        false
    }

    pub fn random(_out: &mut [u8]) -> bool {
        false
    }
}

#[cfg(target_arch = "wasm32")]
pub use browser::*;
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
