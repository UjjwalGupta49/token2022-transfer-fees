mod common;

use {
    common::Env,
    solana_instruction_error::InstructionError,
    solana_keypair::Keypair,
    solana_signer::Signer,
    solana_transaction_error::TransactionError,
};

// spl_token_2022::error::TokenError::OwnerMismatch
const OWNER_MISMATCH: u32 = 4;

#[test]
fn harvest_collects_from_several_accounts_via_remaining_accounts() {
    let mut env = Env::new(100, 5_000);
    let payer = env.payer.insecure_clone();
    env.mint_to(&payer.pubkey(), 1_000_000);
    let (alice, bob, carol) = (Keypair::new(), Keypair::new(), Keypair::new());

    for (who, amount) in [(&alice, 1_000), (&bob, 2_550), (&carol, 600_000)] {
        let ix = env.transfer_ix(&payer.pubkey(), &who.pubkey(), amount);
        env.send(&[ix], &[&payer]).unwrap();
    }
    let atas = [env.ata(&alice.pubkey()), env.ata(&bob.pubkey()), env.ata(&carol.pubkey())];
    // 1% rounded up: 1000 -> 10, 2550 -> 26 (25.5 rounded up), 600000 -> 6000 capped at 5000
    assert_eq!(env.token_state(&atas[0]), (990, 10));
    assert_eq!(env.token_state(&atas[1]), (2_524, 26));
    assert_eq!(env.token_state(&atas[2]), (595_000, 5_000));

    let ix = env.harvest_ix(&atas);
    env.send(&[ix], &[&payer]).unwrap();

    assert_eq!(env.token_state(&atas[0]), (990, 0));
    assert_eq!(env.token_state(&atas[1]), (2_524, 0));
    assert_eq!(env.token_state(&atas[2]), (595_000, 0));
    assert_eq!(u64::from(env.fee_config().withheld_amount), 10 + 26 + 5_000);
}

#[test]
fn withdraw_by_authority_moves_harvested_fees_out_of_the_mint() {
    let mut env = Env::new(100, 5_000);
    let payer = env.payer.insecure_clone();
    let payer_ata = env.mint_to(&payer.pubkey(), 2_000);
    let recipient = Keypair::new();
    let ix = env.transfer_ix(&payer.pubkey(), &recipient.pubkey(), 2_000);
    env.send(&[ix], &[&payer]).unwrap();
    let ix = env.harvest_ix(&[env.ata(&recipient.pubkey())]);
    env.send(&[ix], &[&payer]).unwrap();
    assert_eq!(u64::from(env.fee_config().withheld_amount), 20);

    let ix = env.withdraw_ix(&payer.pubkey(), &payer_ata);
    env.send(&[ix], &[&payer]).unwrap();

    assert_eq!(env.token_state(&payer_ata), (20, 0));
    assert_eq!(u64::from(env.fee_config().withheld_amount), 0);
}

#[test]
fn withdraw_by_non_authority_fails() {
    let mut env = Env::new(100, 5_000);
    let payer = env.payer.insecure_clone();
    let thief = env.new_wallet();
    let recipient = Keypair::new();
    env.mint_to(&payer.pubkey(), 2_000);
    let ix = env.transfer_ix(&payer.pubkey(), &recipient.pubkey(), 2_000);
    env.send(&[ix], &[&payer]).unwrap();
    let ix = env.harvest_ix(&[env.ata(&recipient.pubkey())]);
    env.send(&[ix], &[&payer]).unwrap();
    let thief_ata = env.mint_to(&thief.pubkey(), 0);

    let ix = env.withdraw_ix(&thief.pubkey(), &thief_ata);
    let err = env.send(&[ix], &[&thief]).unwrap_err();

    assert_eq!(err, TransactionError::InstructionError(0, InstructionError::Custom(OWNER_MISMATCH)));
    assert_eq!(env.token_state(&thief_ata), (0, 0));
    assert_eq!(u64::from(env.fee_config().withheld_amount), 20);
}
