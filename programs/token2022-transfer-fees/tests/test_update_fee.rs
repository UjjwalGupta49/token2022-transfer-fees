mod common;

use {common::Env, solana_keypair::Keypair, solana_signer::Signer};

fn send_and_read_withheld(env: &mut Env, amount: u64) -> u64 {
    let payer = env.payer.insecure_clone();
    let recipient = Keypair::new();
    let ix = env.transfer_ix(&payer.pubkey(), &recipient.pubkey(), amount);
    env.send(&[ix], &[&payer]).unwrap();
    env.token_state(&env.ata(&recipient.pubkey())).1
}

#[test]
fn update_fee_waits_two_epochs() {
    let mut env = Env::new(100, 5_000);
    let payer = env.payer.insecure_clone();
    env.mint_to(&payer.pubkey(), 1_000_000);
    env.set_epoch(10);
    assert_eq!(send_and_read_withheld(&mut env, 10_000), 100);

    let ix = env.update_fee_ix(&payer.pubkey(), 500, 5_000);
    env.send(&[ix], &[&payer]).unwrap();

    let config = env.fee_config();
    assert_eq!(u16::from(config.older_transfer_fee.transfer_fee_basis_points), 100);
    assert_eq!(u16::from(config.newer_transfer_fee.transfer_fee_basis_points), 500);
    assert_eq!(u64::from(config.newer_transfer_fee.epoch), 12);

    // epoch 10 (same epoch as the update): still 1%
    assert_eq!(send_and_read_withheld(&mut env, 10_000), 100);
    // epoch 11: still 1%
    env.set_epoch(11);
    assert_eq!(send_and_read_withheld(&mut env, 10_000), 100);
    // epoch 12: the new 5% applies
    env.set_epoch(12);
    assert_eq!(send_and_read_withheld(&mut env, 10_000), 500);
}

#[test]
fn update_fee_by_non_authority_fails() {
    let mut env = Env::new(100, 5_000);
    let stranger = env.new_wallet();
    let ix = env.update_fee_ix(&stranger.pubkey(), 0, 0);
    assert!(env.send(&[ix], &[&stranger]).is_err());
    assert_eq!(u16::from(env.fee_config().newer_transfer_fee.transfer_fee_basis_points), 100);
}
