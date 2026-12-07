Built December 2026.

# token2022-transfer-fees

An Anchor program for Token-2022 mints that charge a fee on every transfer. It creates the mint, sends tokens with the fee taken out, collects the fees, and adds one new transfer: "send enough that the recipient gets exactly X".

## What a transfer fee is

A Token-2022 mint can have the `TransferFeeConfig` extension.
On every transfer, a share of the amount (in basis points, capped at `maximum_fee`) is held back.
The held-back tokens stay in the recipient's token account as "withheld" tokens, which the recipient cannot spend.
Anyone can harvest them to the mint, and the withdraw authority can then move them to any token account.

## Credits

Adapted from the `tokens/token-2022/transfer-fee/anchor` example in Solana Foundation's program-examples:

- Source: https://github.com/solana-foundation/program-examples/tree/main/tokens/token-2022/transfer-fee/anchor
- Commit used: `b8eec21190a91a652921e6b2a74c321151852044`
- Licence: MIT, Copyright (c) 2026 Solana Foundation
- Background: Solana docs, "Transfer Fees": https://solana.com/developers/docs/tokens/extensions/transfer-fees
- Fee math: `spl-token-2022-interface` 2.1.0 (the version in `Cargo.lock`), `src/extension/transfer_fee/mod.rs`

## What changed

- New instruction `transfer_exact_received(amount_received)`. It grosses the amount up with the inverse fee so the recipient gets exactly `amount_received`.
- `transfer` and `transfer_exact_received` share the same accounts struct and one CPI helper.
- `harvest` uses `filter` + `is_ok_and` instead of upstream's `filter_map`. Same behaviour: accounts that are not token accounts of this mint are skipped.
- Removed upstream's `check_mint_data` helper, which re-read the mint and used `assert_eq!`. The tests check the mint instead.
- Upstream's one test is split into 11 focused LiteSVM tests. New ones cover: the max-fee cap, exact-received amounts (540 cases in a loop), a fee update that only applies two epochs later (with an explicit epoch warp), harvest from three accounts in one call, and withdraw or update by a non-authority.
- A TypeScript CLI: `create-mint`, `send`, `send-exact`, `harvest`, `withdraw`, `update-fee`, `show`.
- Anchor 1.2.2 and litesvm 0.15.2. Upstream uses Anchor 1.2.1 and litesvm 0.18.1. See "Build and test" for why litesvm is older.
- Crate renamed from `transfer_fee` to `token2022_transfer_fees`, handlers renamed to `handle_*`.

## Math

### Forward fee

This is what Token-2022 charges when you send `amount`:

```
fee = min(ceil(amount * bps / 10000), maximum_fee)
recipient gets amount - fee
```

The fee is rounded **up**. A 1% fee on 101 tokens is 1.01, so the fee is 2.

The fee changes over time. The mint stores an older and a newer fee. `get_epoch_fee` uses the newer fee once `epoch >= newer_transfer_fee.epoch`, and the older fee before that. `update_fee` sets the newer fee with `epoch = current epoch + 2`.

### Inverse fee

To get `target` into the recipient's account, you need the smallest `amount` where `amount - fee(amount) = target`. The library does it in two steps:

```
calculate_pre_fee_amount(target):
    raw = ceil(target * 10000 / (10000 - bps))
    if raw - target >= maximum_fee: amount = target + maximum_fee
    else:                           amount = raw
calculate_inverse_fee(target) = fee(calculate_pre_fee_amount(target))
```

(With `bps = 0` the amount is `target`. With `bps = 10000` the amount is `target + maximum_fee`.)

`transfer_exact_received` sends `target + inverse_fee` and passes `inverse_fee` as the expected fee. Before it sends, it also computes the forward fee on that amount and fails with `InverseFeeMismatch` if the two differ. The library only promises `fee(x) >= inverse_fee(x - fee(x))`, not equality, so the program checks. That check never fired in the tests.

### Worked examples

All three examples use real program runs. Each number below is an `assert_eq!` in `tests/test_exact_received.rs`.

**(a) 1% fee, max 5000, recipient should get 1000**

- Plain `send 1000`: fee = ceil(10.00) = 10. The recipient gets **990**.
- `send-exact 1000`: raw = ceil(1000 × 10000 / 9900) = ceil(1010.10) = **1011**. The fee on 1011 is ceil(10.11) = **11**. The program sends 1011 and the recipient gets **1000**.
- Why ceil matters: 1000 / 0.99 = 1010.10, and rounding that down to 1010 is one short. The fee on 1010 is ceil(10.10) = 11, so the recipient gets only **999**.

**(b) The naive gross-up is one short**

- 1% fee: "add 1%" gives 100 + 1 = 101. The fee on 101 is ceil(1.01) = 2, so the recipient gets **99**.
- `send-exact 100` sends **102**. The fee on 102 is ceil(1.02) = 2, so the recipient gets **100**.
- 10% fee: sending 10 and sending 11 both deliver **9** (the fees are 1 and 2). `send-exact 9` picks the smaller amount: it sends **10** with fee **1**. That is why the inverse fee (1) can be lower than the forward fee on a bigger amount that nets the same (2).

**(c) The max fee caps the gross-up**

- 1% fee, max 5000. Plain `send 1000000`: 1% is 10000, capped to **5000**. The recipient gets **995000**.
- `send-exact 1000000`: raw = ceil(1000000 × 10000 / 9900) = 1010102. raw − target = 10102 ≥ 5000, so the program sends 1000000 + 5000 = **1005000** with fee **5000**. The recipient gets **1000000**.
- Where the cap starts: sending 499900 costs a fee of **4999**. Sending 499901 costs ceil(4999.01) = **5000**. So `send-exact 494901` sends **499900** (fee 4999), and `send-exact 494999` sends **499999** (fee 5000).

### Why it matters for Meteora

Meteora's DAMM v2 and DBC pools can hold Token-2022 tokens with transfer fees, so integrators need this math to size amounts and slippage.

- DAMM v2 Token 2022 support (lists `TransferFeeConfig` as permissionlessly supported): https://docs.meteora.ag/core-products/damm-v2/token-2022-support
- DAMM v2 CPI guide, error table (`ExceededSlippage` when "Token 2022 transfer fees were not included in the add, remove, or swap thresholds"): https://docs.meteora.ag/developer-guides/damm-v2/rust-integration/cpi
- DBC TypeScript SDK 2.0.0+ (Token 2022 transfer fees on base and quote mints): https://docs.meteora.ag/developer-guides/dbc/typescript-sdk/getting-started

## Instructions and accounts

| Instruction | What it does |
|---|---|
| `initialize(bps, max_fee)` | Creates the mint account, writes `TransferFeeConfig`, then the base mint (2 decimals). The payer becomes mint, freeze, fee and withdraw authority. |
| `transfer(amount)` | Computes the fee for the current epoch and calls `transfer_checked_with_fee`. |
| `transfer_exact_received(amount_received)` | Sends `amount_received + inverse fee`. The recipient gets exactly `amount_received`. |
| `harvest()` | Moves withheld fees from every token account in `remaining_accounts` to the mint. |
| `withdraw()` | Moves harvested fees from the mint to a token account. |
| `update_fee(bps, max_fee)` | Sets the newer fee. It applies two epochs later. |

| Account | Used in | Why it is there |
|---|---|---|
| `payer` | initialize | Pays for the mint account and becomes every authority. |
| `mint_account` | all | The fee mint. A signer in `initialize` because the program creates the account at that address. Mutable elsewhere because harvest, withdraw and update change its fee data. |
| `sender` | transfer, transfer_exact_received | Owns the tokens being sent. Pays rent if the recipient's token account must be created. |
| `recipient` | transfer, transfer_exact_received | The wallet that receives. Only used to derive its token account. |
| `sender_token_account` | transfer, transfer_exact_received | The sender's associated token account for this mint. |
| `recipient_token_account` | transfer, transfer_exact_received | The recipient's associated token account. Created if needed. The fee is withheld here. |
| `authority` | withdraw, update_fee | Must be the mint's withdraw authority (withdraw) or fee authority (update). Token-2022 checks this. |
| `token_account` | withdraw | Where the harvested fees go. |
| `remaining_accounts` | harvest | Token accounts to harvest from. Any number. Accounts of another mint are skipped. |
| `token_program` | all | Token-2022. `Program<Token2022>` rejects the legacy token program. |
| `system_program` | initialize, transfers | Creates the mint account (initialize) and the recipient's token account (transfers). |
| `associated_token_program` | transfers | Creates the recipient's associated token account if it does not exist. |

Harvest has no signer: anyone can move withheld tokens to the mint, and only the withdraw authority can take them out.

## Build and test

- Anchor CLI 1.2.2 (`anchor-lang` and `anchor-spl` 1.2.2)
- Solana CLI 4.1.2 (Agave), `cargo-build-sbf` 4.1.0
- Rust 1.89.0 for host tests, pinned by `rust-toolchain.toml`
- litesvm 0.15.2, `spl-token-2022-interface` 2.1.0
- Node 22.23.2, pnpm 12.6.0, `@anchor-lang/core` 1.2.2, `@solana/web3.js` 1.99.0, `@solana/spl-token` 0.4.15

```bash
anchor build
cargo test
```

The tests use LiteSVM. They load the built program from `target/deploy/token2022_transfer_fees.so`, so run `anchor build` first.

On a fresh clone, `anchor build` creates a new deploy keypair in `target/deploy/` (keypairs are not committed). It prints `Program ID mismatch detected` and still exits 0. The tests use the id in `declare_id!`, so they pass. To deploy under your own id, run `anchor keys sync` and rebuild.

The two-epoch test sets the epoch by hand: it reads the `Clock` sysvar, changes `clock.epoch`, and writes it back with `svm.set_sysvar`. It sends 10000 tokens at epochs 10, 11 and 12 after an update from 1% to 5% at epoch 10. The withheld fee is 100, 100, then 500.

Output from a fresh clone:

```
test example_c_max_fee_caps_the_gross_up ... ok
test example_a_one_percent_receive_1000 ... ok
test example_b_naive_gross_up_is_one_short ... ok
test exact_received_lands_on_target_across_rates_caps_and_amounts ... ok
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.35s
test withdraw_by_authority_moves_harvested_fees_out_of_the_mint ... ok
test withdraw_by_non_authority_fails ... ok
test harvest_collects_from_several_accounts_via_remaining_accounts ... ok
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
test initialize_creates_fee_mint_with_payer_as_authorities ... ok
test upstream_happy_path ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
test update_fee_by_non_authority_fails ... ok
test update_fee_waits_two_epochs ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
```

The exact-received loop runs 9 fee rates (1 to 10000 bps) × 5 caps (0 to 1000000000) × 12 targets (1 to 1000000). In all 540 cases the recipient got exactly the target, and the sender paid target + withheld.

litesvm is on 0.15.2, not the 0.18.x that upstream uses. litesvm 0.16 and later pull in Agave crates that need a newer Rust than the 1.89.0 that `anchor init` pins.

## CLI demo against a local validator

The CLI is in `cli/`. It reads the IDL and types from `target/`, so run `anchor build` first.

```bash
solana-test-validator --reset --ledger test-ledger --slots-per-epoch 64 \
  --bpf-program DAohVHECyrVN5rfeQe4GEhCVZqypNYShPs9MaSYHa4wd target/deploy/token2022_transfer_fees.so

cd cli && pnpm install
# throwaway keys, kept outside the repo
solana-keygen new -o /tmp/fees-wallet.json --no-bip39-passphrase
solana airdrop 10 $(solana-keygen pubkey /tmp/fees-wallet.json) --url localhost
```

Every command takes `--url` (default `http://127.0.0.1:8899`) and `--keypair` (default `~/.config/solana/id.json`). Amounts are in base units. `harvest --from` takes wallet addresses and harvests their associated token accounts. `--slots-per-epoch 64` makes epochs short, so you can watch a fee update take effect.

Output from a run (signatures cut, `--url` and `--keypair` left out):

```
$ pnpm fees create-mint --bps 100 --max 5000
mint FUHvn72AED9t93ZdHn8FsZ9GRJZptP1wUc79mUBMWu6S
minted 1000000 to 5GCn7v3qANEKHSWgpmM96uK653zVmFYD3RPMzNhkNiz

$ pnpm fees send --mint FUHv...Wu6S --to C7WB...6xdD --amount 1000
send 1000: sender paid 1000, recipient got 990, withheld 10

$ pnpm fees send-exact --mint FUHv...Wu6S --to C7WB...6xdD --amount 1000
send-exact 1000: sender paid 1011, recipient got 1000, withheld 11

$ pnpm fees show FUHvn72AED9t93ZdHn8FsZ9GRJZptP1wUc79mUBMWu6S
mint            FUHvn72AED9t93ZdHn8FsZ9GRJZptP1wUc79mUBMWu6S
current epoch   0 (uses newer fee)
older fee       100 bps (1%), max 5000
newer fee       100 bps (1%), max 5000, starts at epoch 0
withheld (mint) 0
fee authority   3pu3uWWXBhkfeRgSNKaTbCeCtYxMPWWF7i7DQLFzawK5
withdraw auth.  3pu3uWWXBhkfeRgSNKaTbCeCtYxMPWWF7i7DQLFzawK5

$ pnpm fees harvest --mint FUHv...Wu6S --from C7WB...6xdD
harvested 1 account(s); mint now holds 21 withheld

$ pnpm fees withdraw --mint FUHv...Wu6S
withdrew 21 to 5GCn7v3qANEKHSWgpmM96uK653zVmFYD3RPMzNhkNiz

$ pnpm fees update-fee --mint FUHv...Wu6S --bps 250 --max 5000
$ pnpm fees show FUHvn72AED9t93ZdHn8FsZ9GRJZptP1wUc79mUBMWu6S
current epoch   0 (uses older fee)
older fee       100 bps (1%), max 5000
newer fee       250 bps (2.5%), max 5000, starts at epoch 2

# later, at epoch 8
$ pnpm fees send --mint FUHv...Wu6S --to C7WB...6xdD --amount 1000
send 1000: sender paid 1000, recipient got 975, withheld 25
$ pnpm fees send-exact --mint FUHv...Wu6S --to C7WB...6xdD --amount 1000
send-exact 1000: sender paid 1026, recipient got 1000, withheld 26
```

## Disclaimer

Learning project. Unaudited. Not for production.

## License

MIT. See `LICENSE`.

Copyright (c) 2026 Ujjwal Gupta. Copyright (c) 2026 Solana Foundation for the parts adapted from program-examples.
