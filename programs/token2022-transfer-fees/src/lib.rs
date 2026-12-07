pub mod error;
pub mod instructions;

use anchor_lang::prelude::*;

pub use instructions::*;

declare_id!("DAohVHECyrVN5rfeQe4GEhCVZqypNYShPs9MaSYHa4wd");

#[program]
pub mod token2022_transfer_fees {
    use super::*;

    pub fn initialize(
        ctx: Context<Initialize>,
        transfer_fee_basis_points: u16,
        maximum_fee: u64,
    ) -> Result<()> {
        instructions::initialize::handle_initialize(ctx, transfer_fee_basis_points, maximum_fee)
    }

    pub fn transfer(ctx: Context<Transfer>, amount: u64) -> Result<()> {
        instructions::transfer::handle_transfer(ctx, amount)
    }

    pub fn transfer_exact_received(ctx: Context<Transfer>, amount_received: u64) -> Result<()> {
        instructions::transfer_exact_received::handle_transfer_exact_received(ctx, amount_received)
    }

    pub fn harvest<'info>(ctx: Context<'info, Harvest<'info>>) -> Result<()> {
        instructions::harvest::handle_harvest(ctx)
    }

    pub fn withdraw(ctx: Context<Withdraw>) -> Result<()> {
        instructions::withdraw::handle_withdraw(ctx)
    }

    pub fn update_fee(
        ctx: Context<UpdateFee>,
        transfer_fee_basis_points: u16,
        maximum_fee: u64,
    ) -> Result<()> {
        instructions::update_fee::handle_update_fee(ctx, transfer_fee_basis_points, maximum_fee)
    }
}
