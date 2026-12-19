use thiserror::Error;

use crate::money::Paisa;

/// Every way a domain rule can reject an operation.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CoreError {
    #[error("amount overflow")]
    Overflow,
    #[error("amount must be greater than zero")]
    NonPositiveAmount,
    #[error("journal entry needs at least two postings")]
    TooFewPostings,
    #[error("journal entry is unbalanced: debits {debits}, credits {credits}")]
    Unbalanced { debits: Paisa, credits: Paisa },
    #[error("installment count must be between 1 and {max}")]
    InvalidInstallmentCount { max: u32 },
    #[error("financed amount is too small for {count} installments")]
    InstallmentTooSmall { count: u32 },
    #[error("date is out of the supported range")]
    DateOutOfRange,
    #[error("pack unit factor must be at least 1")]
    InvalidUnitFactor,
    #[error("quantity must be greater than zero")]
    NonPositiveQuantity,
    #[error("{0}")]
    Invalid(&'static str),
}

pub type CoreResult<T> = Result<T, CoreError>;
