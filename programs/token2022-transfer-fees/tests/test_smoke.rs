mod common;

use {
    anchor_lang::solana_program::program_option::COption,
    anchor_spl::token_2022::spl_token_2022::{
        extension::{transfer_fee::TransferFeeConfig, BaseStateWithExtensions, StateWithExtensions},
        state::Mint,
    },
    common::Env,
    solana_keypair::Keypair,
    solana_signer::Signer,
};

#[test]
fn initialize_creates_fee_mint_with_payer_as_authorities() {
    let env = Env::new(100, 5_000);
    let config: TransferFeeConfig = env.fee_config();
    assert_eq!(u16::from(config.newer_transfer_fee.transfer_fee_basis_points), 100);
    assert_eq!(u64::from(config.newer_transfer_fee.maximum_fee), 5_000);
    assert_eq!(Option::<_>::from(config.transfer_fee_config_authority), Some(env.payer.pubkey()));
    assert_eq!(Option::<_>::from(config.withdraw_withheld_authority), Some(env.payer.pubkey()));

    let account = env.svm.get_account(&env.mint.pubkey()).unwrap();
    let mint = StateWithExtensions::<Mint>::unpack(&account.data).unwrap();
    assert_eq!(mint.base.decimals, 2);
    assert_eq!(mint.base.mint_authority, COption::Some(env.payer.pubkey()));
    assert!(mint.get_extension::<TransferFeeConfig>().is_ok());
}

#[test]
fn upstream_happy_path() {
    let mut env = Env::new(100, 1);
    let payer = env.payer.insecure_clone();
    let recipient = Keypair::new();
    let sender_ata = env.mint_to(&payer.pubkey(), 300);
    let recipient_ata = env.ata(&recipient.pubkey());

    let ix = env.transfer_ix(&payer.pubkey(), &recipient.pubkey(), 100);
    env.send(&[ix], &[&payer]).unwrap();
    assert_eq!(env.token_state(&sender_ata), (200, 0));
    assert_eq!(env.token_state(&recipient_ata), (99, 1));

    let ix = env.transfer_ix(&payer.pubkey(), &recipient.pubkey(), 200);
    env.send(&[ix], &[&payer]).unwrap();
    assert_eq!(env.token_state(&sender_ata), (0, 0));
    assert_eq!(env.token_state(&recipient_ata), (298, 2));
}
