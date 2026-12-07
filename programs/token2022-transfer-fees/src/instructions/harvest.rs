use anchor_lang::prelude::*;
use anchor_spl::token_interface::{
    harvest_withheld_tokens_to_mint, HarvestWithheldTokensToMint, Mint, Token2022, TokenAccount,
};

#[derive(Accounts)]
pub struct Harvest<'info> {
    #[account(mut)]
    pub mint_account: InterfaceAccount<'info, Mint>,
    pub token_program: Program<'info, Token2022>,
}

// Fees sit in each recipient's token account. Harvest moves them to the mint.
// The token accounts come in as remaining_accounts, so one call can take any number of them.
// Anyone can call this; it only moves withheld tokens, never balances.
pub fn handle_harvest<'info>(ctx: Context<'info, Harvest<'info>>) -> Result<()> {
    let mint = ctx.accounts.mint_account.key();
    let sources = ctx
        .remaining_accounts
        .iter()
        .filter(|account| {
            InterfaceAccount::<TokenAccount>::try_from(*account)
                .is_ok_and(|token_account| token_account.mint == mint)
        })
        .cloned()
        .collect::<Vec<_>>();

    harvest_withheld_tokens_to_mint(
        CpiContext::new(
            ctx.accounts.token_program.key(),
            HarvestWithheldTokensToMint {
                token_program_id: ctx.accounts.token_program.to_account_info(),
                mint: ctx.accounts.mint_account.to_account_info(),
            },
        ),
        sources,
    )
}
