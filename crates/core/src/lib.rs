//! Shared domain rules for RetailOS: money, ledger, schedules and sync types.
//!
//! This crate performs no I/O so the exact same rules run on the server and in
//! the desktop app.

pub mod allocation;
pub mod error;
pub mod ledger;
pub mod money;
pub mod posting;
pub mod qty;
pub mod receipt;
pub mod recovery;
pub mod schedule;
pub mod sync;

pub use error::{CoreError, CoreResult};
pub use money::{Bps, Paisa};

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
