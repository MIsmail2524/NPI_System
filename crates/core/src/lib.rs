//! Shared domain rules for NPI System: money, ledger, schedules and sync types.
//!
//! This crate performs no I/O so the exact same rules run on the server and in
//! the desktop app.

/// Version of the shared core, reported by every app.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_set() {
        assert!(!VERSION.is_empty());
    }
}
