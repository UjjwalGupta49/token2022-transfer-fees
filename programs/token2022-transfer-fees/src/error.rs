use anchor_lang::prelude::*;

#[error_code]
pub enum FeeError {
    #[msg("Fee math overflowed")]
    MathOverflow,
}
