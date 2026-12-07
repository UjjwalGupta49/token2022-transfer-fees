#![allow(dead_code)]

use {
    anchor_lang::{
        solana_program::{
            clock::Clock,
            instruction::{AccountMeta, Instruction},
            pubkey::Pubkey,
            system_program,
        },
        InstructionData, ToAccountMetas,
    },
    anchor_spl::{
        associated_token::{
            self, get_associated_token_address_with_program_id,
            spl_associated_token_account::instruction::create_associated_token_account_idempotent,
        },
        token_2022::spl_token_2022::{
            self,
            extension::{
                transfer_fee::{TransferFeeAmount, TransferFeeConfig},
                BaseStateWithExtensions, StateWithExtensions,
            },
            state::{Account as TokenAccount, Mint},
        },
    },
    litesvm::LiteSVM,
    solana_keypair::Keypair,
    solana_message::{Message, VersionedMessage},
    solana_signer::Signer,
    solana_transaction::versioned::VersionedTransaction,
    solana_transaction_error::TransactionError,
    token2022_transfer_fees as program,
};

pub struct Env {
    pub svm: LiteSVM,
    pub payer: Keypair,
    pub mint: Keypair,
}

impl Env {
    pub fn new(bps: u16, max_fee: u64) -> Self {
        let mut svm = LiteSVM::new();
        let bytes = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../target/deploy/token2022_transfer_fees.so"
        ));
        svm.add_program(program::id(), bytes).unwrap();
        let payer = Keypair::new();
        svm.airdrop(&payer.pubkey(), 100_000_000_000).unwrap();
        let mut env = Env { svm, payer, mint: Keypair::new() };
        let ix = env.initialize_ix(bps, max_fee);
        let (payer, mint) = (env.payer.insecure_clone(), env.mint.insecure_clone());
        env.send(&[ix], &[&payer, &mint]).unwrap();
        env
    }

    pub fn send(&mut self, ixs: &[Instruction], signers: &[&Keypair]) -> Result<(), TransactionError> {
        let msg = Message::new_with_blockhash(ixs, Some(&signers[0].pubkey()), &self.svm.latest_blockhash());
        let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), signers).unwrap();
        let result = self.svm.send_transaction(tx).map(|_| ()).map_err(|e| e.err);
        self.svm.expire_blockhash();
        result
    }

    pub fn ata(&self, owner: &Pubkey) -> Pubkey {
        get_associated_token_address_with_program_id(owner, &self.mint.pubkey(), &spl_token_2022::ID)
    }

    pub fn mint_to(&mut self, owner: &Pubkey, amount: u64) -> Pubkey {
        let ata = self.ata(owner);
        let ixs = [
            create_associated_token_account_idempotent(
                &self.payer.pubkey(),
                owner,
                &self.mint.pubkey(),
                &spl_token_2022::ID,
            ),
            spl_token_2022::instruction::mint_to(
                &spl_token_2022::ID,
                &self.mint.pubkey(),
                &ata,
                &self.payer.pubkey(),
                &[],
                amount,
            )
            .unwrap(),
        ];
        let payer = self.payer.insecure_clone();
        self.send(&ixs, &[&payer]).unwrap();
        ata
    }

    pub fn new_wallet(&mut self) -> Keypair {
        let wallet = Keypair::new();
        self.svm.airdrop(&wallet.pubkey(), 10_000_000_000).unwrap();
        wallet
    }

    /// (balance, withheld) of a token account
    pub fn token_state(&self, token_account: &Pubkey) -> (u64, u64) {
        let account = self.svm.get_account(token_account).unwrap();
        let state = StateWithExtensions::<TokenAccount>::unpack(&account.data).unwrap();
        let withheld = state.get_extension::<TransferFeeAmount>().unwrap().withheld_amount;
        (state.base.amount, withheld.into())
    }

    pub fn fee_config(&self) -> TransferFeeConfig {
        let account = self.svm.get_account(&self.mint.pubkey()).unwrap();
        let state = StateWithExtensions::<Mint>::unpack(&account.data).unwrap();
        *state.get_extension::<TransferFeeConfig>().unwrap()
    }

    pub fn set_epoch(&mut self, epoch: u64) {
        let mut clock = self.svm.get_sysvar::<Clock>();
        clock.epoch = epoch;
        self.svm.set_sysvar(&clock);
    }

    pub fn initialize_ix(&self, bps: u16, max_fee: u64) -> Instruction {
        Instruction::new_with_bytes(
            program::id(),
            &program::instruction::Initialize { transfer_fee_basis_points: bps, maximum_fee: max_fee }.data(),
            program::accounts::Initialize {
                payer: self.payer.pubkey(),
                mint_account: self.mint.pubkey(),
                token_program: spl_token_2022::ID,
                system_program: system_program::ID,
            }
            .to_account_metas(None),
        )
    }

    pub fn transfer_ix(&self, sender: &Pubkey, recipient: &Pubkey, amount: u64) -> Instruction {
        Instruction::new_with_bytes(
            program::id(),
            &program::instruction::Transfer { amount }.data(),
            self.transfer_accounts(sender, recipient),
        )
    }

    pub fn transfer_exact_received_ix(&self, sender: &Pubkey, recipient: &Pubkey, amount_received: u64) -> Instruction {
        Instruction::new_with_bytes(
            program::id(),
            &program::instruction::TransferExactReceived { amount_received }.data(),
            self.transfer_accounts(sender, recipient),
        )
    }

    fn transfer_accounts(&self, sender: &Pubkey, recipient: &Pubkey) -> Vec<AccountMeta> {
        program::accounts::Transfer {
            sender: *sender,
            recipient: *recipient,
            mint_account: self.mint.pubkey(),
            sender_token_account: self.ata(sender),
            recipient_token_account: self.ata(recipient),
            token_program: spl_token_2022::ID,
            associated_token_program: associated_token::ID,
            system_program: system_program::ID,
        }
        .to_account_metas(None)
    }

    pub fn harvest_ix(&self, sources: &[Pubkey]) -> Instruction {
        let mut accounts = program::accounts::Harvest {
            mint_account: self.mint.pubkey(),
            token_program: spl_token_2022::ID,
        }
        .to_account_metas(None);
        accounts.extend(sources.iter().map(|source| AccountMeta::new(*source, false)));
        Instruction::new_with_bytes(program::id(), &program::instruction::Harvest {}.data(), accounts)
    }

    pub fn withdraw_ix(&self, authority: &Pubkey, destination: &Pubkey) -> Instruction {
        Instruction::new_with_bytes(
            program::id(),
            &program::instruction::Withdraw {}.data(),
            program::accounts::Withdraw {
                authority: *authority,
                mint_account: self.mint.pubkey(),
                token_account: *destination,
                token_program: spl_token_2022::ID,
            }
            .to_account_metas(None),
        )
    }

    pub fn update_fee_ix(&self, authority: &Pubkey, bps: u16, max_fee: u64) -> Instruction {
        Instruction::new_with_bytes(
            program::id(),
            &program::instruction::UpdateFee { transfer_fee_basis_points: bps, maximum_fee: max_fee }.data(),
            program::accounts::UpdateFee {
                authority: *authority,
                mint_account: self.mint.pubkey(),
                token_program: spl_token_2022::ID,
            }
            .to_account_metas(None),
        )
    }
}
