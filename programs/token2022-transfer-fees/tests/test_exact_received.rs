mod common;

use {common::Env, solana_keypair::Keypair, solana_signer::Signer};

/// Sends with transfer_exact_received to a fresh wallet.
/// Returns (tokens that left the sender, recipient balance, withheld on recipient).
fn send_exact(env: &mut Env, amount_received: u64) -> (u64, u64, u64) {
    let payer = env.payer.insecure_clone();
    let sender_ata = env.ata(&payer.pubkey());
    let before = env.token_state(&sender_ata).0;
    let recipient = Keypair::new();
    let ix = env.transfer_exact_received_ix(&payer.pubkey(), &recipient.pubkey(), amount_received);
    env.send(&[ix], &[&payer]).unwrap();
    let (received, withheld) = env.token_state(&env.ata(&recipient.pubkey()));
    (before - env.token_state(&sender_ata).0, received, withheld)
}

fn send_plain(env: &mut Env, amount: u64) -> (u64, u64) {
    let payer = env.payer.insecure_clone();
    let recipient = Keypair::new();
    let ix = env.transfer_ix(&payer.pubkey(), &recipient.pubkey(), amount);
    env.send(&[ix], &[&payer]).unwrap();
    env.token_state(&env.ata(&recipient.pubkey()))
}

fn funded(bps: u16, max_fee: u64) -> Env {
    let mut env = Env::new(bps, max_fee);
    let payer = env.payer.pubkey();
    env.mint_to(&payer, 1_000_000_000_000);
    env
}

#[test]
fn example_a_one_percent_receive_1000() {
    let mut env = funded(100, 5_000);
    assert_eq!(send_plain(&mut env, 1_000), (990, 10));
    assert_eq!(send_exact(&mut env, 1_000), (1_011, 1_000, 11));
    // 1010 is not enough: the fee on 1010 is ceil(10.1) = 11
    assert_eq!(send_plain(&mut env, 1_010), (999, 11));
}

#[test]
fn example_b_naive_gross_up_is_one_short() {
    let mut env = funded(100, 5_000);
    // naive: 100 + 1% of 100 = 101, but the fee on 101 is ceil(1.01) = 2
    assert_eq!(send_plain(&mut env, 101), (99, 2));
    assert_eq!(send_exact(&mut env, 100), (102, 100, 2));
    // at 10%, sending 10 or 11 both deliver 9; the program picks the smaller, 10
    let mut env = funded(1_000, 1_000_000);
    assert_eq!(send_plain(&mut env, 11), (9, 2));
    assert_eq!(send_exact(&mut env, 9), (10, 9, 1));
}

#[test]
fn example_c_max_fee_caps_the_gross_up() {
    let mut env = funded(100, 5_000);
    assert_eq!(send_plain(&mut env, 1_000_000), (995_000, 5_000));
    assert_eq!(send_exact(&mut env, 1_000_000), (1_005_000, 1_000_000, 5_000));
    // the fee hits the cap once 499901 is sent: ceil(4999.01) = 5000
    assert_eq!(send_plain(&mut env, 499_900), (494_901, 4_999));
    assert_eq!(send_plain(&mut env, 499_901), (494_901, 5_000));
    assert_eq!(send_exact(&mut env, 494_901), (499_900, 494_901, 4_999));
    assert_eq!(send_exact(&mut env, 494_999), (499_999, 494_999, 5_000));
}

#[test]
fn exact_received_lands_on_target_across_rates_caps_and_amounts() {
    let rates = [1, 33, 100, 250, 333, 1_000, 5_000, 9_999, 10_000];
    let caps = [0, 1, 7, 5_000, 1_000_000_000];
    let amounts = [1, 2, 9, 99, 100, 101, 199, 999, 1_000, 2_550, 123_457, 1_000_000];
    let mut checked = 0;
    for bps in rates {
        for max_fee in caps {
            let mut env = funded(bps, max_fee);
            for target in amounts {
                let (sent, received, withheld) = send_exact(&mut env, target);
                assert_eq!(received, target, "bps {bps} max {max_fee} target {target}");
                assert_eq!(sent, target + withheld);
                assert!(withheld <= max_fee);
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 9 * 5 * 12);
}
