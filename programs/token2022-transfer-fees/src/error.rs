use anchor_lang::prelude::*;

#[error_code]
pub enum FeeError {
    #[msg("Fee math overflowed")]
    MathOverflow,
    #[msg("Inverse fee does not match the forward fee on the gross amount")]
    InverseFeeMismatch,
}
