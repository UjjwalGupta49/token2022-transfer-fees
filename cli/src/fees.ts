import { readFileSync } from "node:fs";
import { homedir } from "node:os";
import { parseArgs } from "node:util";
import anchor from "@anchor-lang/core";
import { Connection, Keypair, PublicKey } from "@solana/web3.js";
import {
  createAssociatedTokenAccountIdempotent,
  getAccount,
  getAssociatedTokenAddressSync,
  getMint,
  getTransferFeeAmount,
  getTransferFeeConfig,
  mintTo,
  TOKEN_2022_PROGRAM_ID,
  type TransferFee,
} from "@solana/spl-token";
import type { Token2022TransferFees } from "../../target/types/token2022_transfer_fees.js";

// @anchor-lang/core is CommonJS; BN and Wallet are only reachable from its default export under Node ESM.
const { AnchorProvider, BN, Program, Wallet } = anchor;

const IDL_PATH = new URL("../../target/idl/token2022_transfer_fees.json", import.meta.url);

const { positionals, values } = parseArgs({
  allowPositionals: true,
  options: {
    url: { type: "string", default: "http://127.0.0.1:8899" },
    keypair: { type: "string", default: `${homedir()}/.config/solana/id.json` },
    bps: { type: "string" },
    max: { type: "string" },
    supply: { type: "string", default: "1000000" },
    mint: { type: "string" },
    to: { type: "string" },
    amount: { type: "string" },
    from: { type: "string" },
    help: { type: "boolean", short: "h" },
  },
});

const USAGE = `usage: pnpm fees <command> [--flags]

commands:
  create-mint --bps <u16> --max <u64> [--supply <u64>]   new fee mint, mints --supply to you
  send        --mint <pubkey> --to <pubkey> --amount <u64>  recipient gets amount minus fee
  send-exact  --mint <pubkey> --to <pubkey> --amount <u64>  recipient gets exactly amount
  harvest     --mint <pubkey> --from <pubkey,pubkey,...>    move withheld fees to the mint
  withdraw    --mint <pubkey>                               move harvested fees to your account
  update-fee  --mint <pubkey> --bps <u16> --max <u64>       new fee, applies two epochs later
  show        <mint>                                        older/newer fee and when newer starts

common flags:
  --url <rpc>        default http://127.0.0.1:8899
  --keypair <path>   default ~/.config/solana/id.json`;

const commands: Record<string, () => Promise<void>> = {
  "create-mint": createFeeMint,
  send: () => send(false),
  "send-exact": () => send(true),
  harvest,
  withdraw,
  "update-fee": updateFee,
  show,
};

const command = commands[positionals[0] ?? ""];
if (values.help || !command) {
  console.log(USAGE);
  process.exit(values.help ? 0 : 1);
}

function loadKeypair(path: string): Keypair {
  return Keypair.fromSecretKey(Uint8Array.from(JSON.parse(readFileSync(path, "utf8"))));
}

function required(name: keyof typeof values): string {
  const value = values[name];
  if (typeof value !== "string") throw new Error(`--${name} is required`);
  return value;
}

const connection = new Connection(values.url!, "confirmed");
const payer = loadKeypair(values.keypair!);
const provider = new AnchorProvider(connection, new Wallet(payer), { commitment: "confirmed" });
const idl = JSON.parse(readFileSync(IDL_PATH, "utf8")) as Token2022TransferFees;
const program = new Program<Token2022TransferFees>(idl, provider);

const ata = (mint: PublicKey, owner: PublicKey) =>
  getAssociatedTokenAddressSync(mint, owner, true, TOKEN_2022_PROGRAM_ID);

async function balanceAndWithheld(account: PublicKey): Promise<[bigint, bigint]> {
  const state = await getAccount(connection, account, "confirmed", TOKEN_2022_PROGRAM_ID);
  return [state.amount, getTransferFeeAmount(state)?.withheldAmount ?? 0n];
}

async function createFeeMint() {
  const mint = Keypair.generate();
  const sig = await program.methods
    .initialize(Number(required("bps")), new BN(required("max")))
    .accounts({ payer: payer.publicKey, mintAccount: mint.publicKey })
    .signers([mint])
    .rpc();
  const holder = await createAssociatedTokenAccountIdempotent(
    connection, payer, mint.publicKey, payer.publicKey, undefined, TOKEN_2022_PROGRAM_ID,
  );
  await mintTo(connection, payer, mint.publicKey, holder, payer, BigInt(values.supply!), [], undefined, TOKEN_2022_PROGRAM_ID);
  console.log(`mint ${mint.publicKey.toBase58()}\nminted ${values.supply} to ${holder.toBase58()}\ntx ${sig}`);
}

async function send(exact: boolean) {
  const mint = new PublicKey(required("mint"));
  const to = new PublicKey(required("to"));
  const amount = new BN(required("amount"));
  const sender = ata(mint, payer.publicKey);
  const recipient = ata(mint, to);
  const [senderBefore] = await balanceAndWithheld(sender);
  const [recvBefore, heldBefore] = (await connection.getAccountInfo(recipient))
    ? await balanceAndWithheld(recipient)
    : [0n, 0n];

  const accounts = { sender: payer.publicKey, recipient: to, mintAccount: mint };
  const method = exact ? program.methods.transferExactReceived(amount) : program.methods.transfer(amount);
  const sig = await method.accounts(accounts).rpc();

  const [senderAfter] = await balanceAndWithheld(sender);
  const [recvAfter, heldAfter] = await balanceAndWithheld(recipient);
  console.log(
    `${exact ? "send-exact" : "send"} ${amount}: sender paid ${senderBefore - senderAfter}, ` +
      `recipient got ${recvAfter - recvBefore}, withheld ${heldAfter - heldBefore}\ntx ${sig}`,
  );
}

async function harvest() {
  const mint = new PublicKey(required("mint"));
  const sources = required("from").split(",").map((key) => ata(mint, new PublicKey(key)));
  const sig = await program.methods
    .harvest()
    .accounts({ mintAccount: mint })
    .remainingAccounts(sources.map((pubkey) => ({ pubkey, isSigner: false, isWritable: true })))
    .rpc();
  const config = getTransferFeeConfig(await getMint(connection, mint, "confirmed", TOKEN_2022_PROGRAM_ID));
  console.log(`harvested ${sources.length} account(s); mint now holds ${config?.withheldAmount} withheld\ntx ${sig}`);
}

async function withdraw() {
  const mint = new PublicKey(required("mint"));
  const destination = ata(mint, payer.publicKey);
  const [before] = await balanceAndWithheld(destination);
  const sig = await program.methods
    .withdraw()
    .accounts({ authority: payer.publicKey, mintAccount: mint, tokenAccount: destination })
    .rpc();
  const [after] = await balanceAndWithheld(destination);
  console.log(`withdrew ${after - before} to ${destination.toBase58()}\ntx ${sig}`);
}

async function updateFee() {
  const mint = new PublicKey(required("mint"));
  const sig = await program.methods
    .updateFee(Number(required("bps")), new BN(required("max")))
    .accounts({ authority: payer.publicKey, mintAccount: mint })
    .rpc();
  console.log(`tx ${sig}`);
}

async function show() {
  const mint = new PublicKey(positionals[1] ?? required("mint"));
  const config = getTransferFeeConfig(await getMint(connection, mint, "confirmed", TOKEN_2022_PROGRAM_ID));
  if (!config) throw new Error(`${mint.toBase58()} has no transfer fee extension`);
  const { epoch } = await connection.getEpochInfo("confirmed");
  const fmt = (fee: TransferFee) =>
    `${fee.transferFeeBasisPoints} bps (${fee.transferFeeBasisPoints / 100}%), max ${fee.maximumFee}`;
  const active = BigInt(epoch) >= config.newerTransferFee.epoch ? "newer" : "older";
  console.log(`mint            ${mint.toBase58()}`);
  console.log(`current epoch   ${epoch} (uses ${active} fee)`);
  console.log(`older fee       ${fmt(config.olderTransferFee)}`);
  console.log(`newer fee       ${fmt(config.newerTransferFee)}, starts at epoch ${config.newerTransferFee.epoch}`);
  console.log(`withheld (mint) ${config.withheldAmount}`);
  console.log(`fee authority   ${config.transferFeeConfigAuthority.toBase58()}`);
  console.log(`withdraw auth.  ${config.withdrawWithheldAuthority.toBase58()}`);
}

await command();
