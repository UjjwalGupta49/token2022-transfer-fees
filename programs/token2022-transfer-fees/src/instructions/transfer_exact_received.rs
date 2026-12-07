use anchor_lang::prelude::*;

use crate::{error::FeeError, instructions::transfer::Transfer};

// Sends enough that the recipient ends up with exactly `amount_received`.
// The inverse fee picks the smallest gross amount that nets the target.
pub fn handle_transfer_exact_received(ctx: Context<Transfer>, amount_received: u64) -> Result<()> {
    let epoch = Clock::get()?.epoch;
    let config = ctx.accounts.fee_config()?;
    let fee = config
        .calculate_inverse_epoch_fee(epoch, amount_received)
        .ok_or(FeeError::MathOverflow)?;
    let amount = amount_received.checked_add(fee).ok_or(FeeError::MathOverflow)?;

    // The library only promises fee(gross) >= inverse fee, so check the forward fee
    // on the gross amount is the same number before sending.
    let forward_fee = config.calculate_epoch_fee(epoch, amount).ok_or(FeeError::MathOverflow)?;
    require_eq!(forward_fee, fee, FeeError::InverseFeeMismatch);

    ctx.accounts.send(amount, fee)?;
    msg!("sent {} fee {} received {}", amount, fee, amount_received);
    Ok(())
}
