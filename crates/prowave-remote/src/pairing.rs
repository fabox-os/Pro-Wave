//! The pairing code: six digits shown on the computer, typed on the device. Guessing is made
//! hopeless rather than slow: a few wrong codes change the code and close pairing for a while.
use std::time::{Duration, Instant};

/// Wrong codes before the code changes.
pub const MAX_FAILURES: u32 = 5;
/// How long no code is accepted after that.
pub const LOCKOUT: Duration = Duration::from_secs(30);

pub(crate) struct Pairing {
    code: String,
    failures: u32,
    locked_until: Option<Instant>,
}

fn new_code() -> std::io::Result<String> {
    // Reject the top of the range so that every code is as likely as any other.
    loop {
        let mut bytes = [0u8; 4];
        getrandom::fill(&mut bytes).map_err(|e| std::io::Error::other(e.to_string()))?;
        let n = u32::from_le_bytes(bytes);
        if n < u32::MAX - u32::MAX % 1_000_000 {
            return Ok(format!("{:06}", n % 1_000_000));
        }
    }
}

/// Compares without stopping at the first different byte.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Attempt {
    Paired,
    Wrong,
    LockedOut,
}

impl Pairing {
    pub fn new() -> std::io::Result<Self> {
        Ok(Self {
            code: new_code()?,
            failures: 0,
            locked_until: None,
        })
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn attempt(&mut self, typed: &str, now: Instant) -> Attempt {
        if self.locked_until.is_some_and(|until| now < until) {
            return Attempt::LockedOut;
        }
        if same(typed, &self.code) {
            self.failures = 0;
            return Attempt::Paired;
        }
        self.failures += 1;
        if self.failures >= MAX_FAILURES {
            self.failures = 0;
            self.locked_until = Some(now + LOCKOUT);
            // The system's generator failing keeps pairing closed rather than the old code.
            self.code = new_code().unwrap_or_default();
        }
        Attempt::Wrong
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_code_pairs_and_wrong_codes_lock_and_change_it() {
        let mut p = Pairing::new().unwrap();
        let now = Instant::now();
        let code = p.code().to_string();
        assert_eq!(code.len(), 6);
        assert!(code.bytes().all(|b| b.is_ascii_digit()));
        assert_eq!(p.attempt(&code, now), Attempt::Paired);
        assert_eq!(p.attempt("", now), Attempt::Wrong);
        for _ in 1..MAX_FAILURES {
            assert_eq!(p.attempt("abcdef", now), Attempt::Wrong);
        }
        assert_ne!(p.code(), code, "the code changes after too many wrong ones");
        let next = p.code().to_string();
        assert_eq!(p.attempt(&next, now), Attempt::LockedOut);
        assert_eq!(p.attempt(&next, now + LOCKOUT), Attempt::Paired);
    }

    #[test]
    fn codes_differ_between_servers() {
        let codes: std::collections::HashSet<String> =
            (0..20).map(|_| new_code().unwrap()).collect();
        assert!(codes.len() > 15);
    }
}
