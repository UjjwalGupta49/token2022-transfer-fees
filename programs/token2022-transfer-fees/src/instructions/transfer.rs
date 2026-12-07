use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::AssociatedToken,
    token_2022::spl_token_2022::{
        extension::{transfer_fee::TransferFeeConfig, BaseStateWithExtensions, StateWithExtensions},
        state::Mint as MintState,
    },
    token_interface::{
        transfer_checked_with_fee, Mint, Token2022, TokenAccount, TransferCheckedWithFee,
    },
};

use crate::error::FeeError;

#[derive(Accounts)]
pub struct Transfer<'info> {
    #[account(mut)]
    pub sender: Signer<'info>,
    pub recipient: SystemAccount<'info>,
    #[account(mut)]
    pub mint_account: InterfaceAccount<'info, Mint>,
    #[account(
        mut,
        associated_token::mint = mint_account,
        associated_token::authority = sender,
        associated_token::token_program = token_program
    )]
    pub sender_token_account: InterfaceAccount<'info, TokenAccount>,
    #[account(
        init_if_needed,
        payer = sender,
        associated_token::mint = mint_account,
        associated_token::authority = recipient,
        associated_token::token_program = token_program
    )]
    pub recipient_token_account: InterfaceAccount<'info, TokenAccount>,
    pub token_program: Program<'info, Token2022>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

impl<'info> Transfer<'info> {
    pub fn fee_config(&self) -> Result<TransferFeeConfig> {
        let mint = self.mint_account.to_account_info();
        let data = mint.try_borrow_data()?;
        let state = StateWithExtensions::<MintState>::unpack(&data)?;
        Ok(*state.get_extension::<TransferFeeConfig>()?)
    }

    // Token-2022 rejects the transfer unless `fee` equals the fee it computes itself,
    // and keeps that fee in the recipient account as "withheld" tokens.
    pub fn send(&self, amount: u64, fee: u64) -> Result<()> {
        transfer_checked_with_fee(
            CpiContext::new(
                self.token_program.key(),
                TransferCheckedWithFee {
                    token_program_id: self.token_program.to_account_info(),
                    source: self.sender_token_account.to_account_info(),
                    mint: self.mint_account.to_account_info(),
                    destination: self.recipient_token_account.to_account_info(),
                    authority: self.sender.to_account_info(),
                },
            ),
            amount,
            self.mint_account.decimals,
            fee,
        )
    }
}

pub fn handle_transfer(ctx: Context<Transfer>, amount: u64) -> Result<()> {
    let epoch = Clock::get()?.epoch;
    let fee = ctx
        .accounts
        .fee_config()?
        .calculate_epoch_fee(epoch, amount)
        .ok_or(FeeError::MathOverflow)?;
    ctx.accounts.send(amount, fee)?;
    msg!("sent {} fee {}", amount, fee);
    Ok(())
}
