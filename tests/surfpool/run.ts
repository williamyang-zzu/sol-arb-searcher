import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { spawnSync } from "node:child_process";

import { BN } from "@coral-xyz/anchor";
import DLMM, { MEMO_PROGRAM_ID, deriveEventAuthority } from "@meteora-ag/dlmm";
import {
  AMM_GLOBAL_VOLUME_ACCUMULATOR_PDA,
  PUMP_AMM_EVENT_AUTHORITY_PDA,
  PUMP_AMM_PROGRAM_ID,
  PUMP_FEE_PROGRAM_ID,
  ammCreatorVaultPda,
  getPumpAmmProgram,
  userVolumeAccumulatorPda,
} from "@pump-fun/pump-sdk";
import { GLOBAL_CONFIG_PDA, poolV2Pda } from "@pump-fun/pump-swap-sdk";
import {
  ASSOCIATED_TOKEN_PROGRAM_ID,
  NATIVE_MINT,
  TOKEN_2022_PROGRAM_ID,
  TOKEN_PROGRAM_ID,
  getAssociatedTokenAddressSync,
} from "@solana/spl-token";
import { Surfnet } from "@solana/surfpool";
import {
  AddressLookupTableAccount,
  AddressLookupTableProgram,
  Connection,
  Keypair,
  PublicKey,
  sendAndConfirmTransaction,
  SystemProgram,
  Transaction,
  TransactionInstruction,
} from "@solana/web3.js";

const EXECUTOR_PROGRAM_ID = new PublicKey(
  "RoroSC7cukdtr1WFantguWKcZ9KTwqjnMRJYo9EcL51",
);
const METEORA_PROGRAM_ID = new PublicKey(
  "LBUZKhRxPF3XUpBCjp4YzTKgLccjZhTSDM9YuVaPwxo",
);
const METEORA_ACTIVE_ID_OFFSET = 76;

type Scenario =
  | "best-forward"
  | "best-reverse"
  | "best-dynamic-forward"
  | "best-dynamic-reverse"
  | "fixed-forward"
  | "fixed-reverse";

interface AccountFixture {
  address: string;
  owner: string;
  slot: number;
  dataBase64: string;
}

let currentStage = "initialization";

function safeErrorCategory(error: unknown): string {
  const message = String(error).toLowerCase();
  if (message.includes("429") || message.includes("rate limit")) {
    return "rpc-rate-limit";
  }
  if (message.includes("timeout") || message.includes("timed out")) {
    return "rpc-timeout";
  }
  if (message.includes("not found")) return "account-missing";
  if (message.includes("decode") || message.includes("layout")) {
    return "decode-failure";
  }
  if (
    message.includes("cannot read properties") ||
    message.includes("undefined") ||
    message.includes("null")
  ) {
    return "unexpected-null";
  }
  if (message.includes("fetch") || message.includes("network")) {
    return "rpc-transport";
  }
  return "unclassified";
}

function safeErrorSummary(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  return message
    .split("\n", 1)[0]
    .replace(/https?:\/\/[^\s"'`]+/giu, "[redacted-url]")
    .replace(
      /(?:api[-_]?key|token|authorization)\s*[=:]\s*[^\s,;]+/giu,
      "$1=[redacted]",
    )
    .replace(/[A-Za-z0-9_-]{24,}/gu, "[redacted-value]")
    .slice(0, 240);
}

function required(name: string): string {
  const value = process.env[name];
  if (!value) throw new Error(`missing required configuration ${name}`);
  return value;
}

function positiveSafeInteger(name: string, fallback: string): number {
  const value = Number(process.env[name] ?? fallback);
  if (!Number.isSafeInteger(value) || value <= 0) {
    throw new Error(`${name} must be a positive safe integer`);
  }
  return value;
}

function boundedActiveIdDrift(): number {
  const value = Number(process.env.SURFPOOL_ACTIVE_ID_DRIFT_BINS ?? "0");
  if (!Number.isSafeInteger(value) || Math.abs(value) > 32) {
    throw new Error(
      "SURFPOOL_ACTIVE_ID_DRIFT_BINS must be an integer from -32 through 32",
    );
  }
  return value;
}

function scenarioFromEnvironment(): Scenario {
  const value = process.env.SURFPOOL_SCENARIO ?? "best-forward";
  if (
    value !== "best-forward" &&
    value !== "best-reverse" &&
    value !== "best-dynamic-forward" &&
    value !== "best-dynamic-reverse" &&
    value !== "fixed-forward" &&
    value !== "fixed-reverse"
  ) {
    throw new Error("SURFPOOL_SCENARIO is invalid");
  }
  return value;
}

function lockValue(lock: string, name: string): string {
  const match = lock.match(new RegExp(`^${name} = "([^"]+)"$`, "m"));
  if (!match) throw new Error(`executor lock is missing ${name}`);
  return match[1];
}

function lockNumber(lock: string, name: string): number {
  const match = lock.match(new RegExp(`^${name} = ([0-9]+)$`, "m"));
  if (!match) throw new Error(`executor lock is missing ${name}`);
  return Number(match[1]);
}

function verifyExecutorArtifact(path: string): void {
  const lock = readFileSync(resolve("executor-version.lock"), "utf8");
  const artifact = readFileSync(path);
  const actualHash = createHash("sha256").update(artifact).digest("hex");
  if (actualHash !== lockValue(lock, "executor_so_sha256")) {
    throw new Error(
      "Executor artifact hash does not match executor-version.lock",
    );
  }
  if (artifact.byteLength !== lockNumber(lock, "executor_so_size_bytes")) {
    throw new Error(
      "Executor artifact size does not match executor-version.lock",
    );
  }
}

async function captureAccount(
  connection: Connection,
  address: PublicKey,
): Promise<AccountFixture> {
  const response = await connection.getAccountInfoAndContext(
    address,
    "processed",
  );
  if (!response.value)
    throw new Error("required protocol account was not found");
  return {
    address: address.toBase58(),
    owner: response.value.owner.toBase58(),
    slot: response.context.slot,
    dataBase64: Buffer.from(response.value.data).toString("base64"),
  };
}

async function sendLegacy(
  connection: Connection,
  trader: Keypair,
  ...instructions: TransactionInstruction[]
): Promise<string> {
  for (let attempt = 0; attempt < 3; attempt += 1) {
    try {
      return await sendAndConfirmTransaction(
        connection,
        new Transaction().add(...instructions),
        [trader],
        { commitment: "processed", preflightCommitment: "processed" },
      );
    } catch (error) {
      if (!String(error).includes("Blockhash not found") || attempt === 2) {
        throw error;
      }
    }
  }
  throw new Error("unreachable transaction retry state");
}

async function createLookupTable(
  connection: Connection,
  trader: Keypair,
  addresses: PublicKey[],
): Promise<AddressLookupTableAccount> {
  const recentSlot = await connection.getSlot("processed");
  const [createInstruction, address] =
    AddressLookupTableProgram.createLookupTable({
      authority: trader.publicKey,
      payer: trader.publicKey,
      recentSlot,
    });
  await sendLegacy(connection, trader, createInstruction);
  const unique = [...new Set(addresses.map(String))]
    .map((value) => new PublicKey(value))
    .filter((value) => !value.equals(trader.publicKey));
  for (let index = 0; index < unique.length; index += 20) {
    await sendLegacy(
      connection,
      trader,
      AddressLookupTableProgram.extendLookupTable({
        authority: trader.publicKey,
        payer: trader.publicKey,
        lookupTable: address,
        addresses: unique.slice(index, index + 20),
      }),
    );
  }
  await sendLegacy(
    connection,
    trader,
    SystemProgram.transfer({
      fromPubkey: trader.publicKey,
      toPubkey: trader.publicKey,
      lamports: 0,
    }),
  );
  const response = await connection.getAddressLookupTable(address, {
    commitment: "processed",
  });
  if (!response.value) throw new Error("Surfpool did not activate the ALT");
  return response.value;
}

async function setTokenAccountAmount(
  surfnet: Surfnet,
  connection: Connection,
  address: PublicKey,
  amount: bigint,
): Promise<void> {
  const account = await connection.getAccountInfo(address, "processed");
  if (!account) throw new Error("controlled token account was not found");
  const data = Buffer.from(account.data);
  const currentAmount = data.readBigUInt64LE(64);
  const controlledLamports = BigInt(account.lamports) + amount - currentAmount;
  if (
    controlledLamports < 0n ||
    controlledLamports > BigInt(Number.MAX_SAFE_INTEGER)
  ) {
    throw new Error(
      "controlled native token account lamports are out of range",
    );
  }
  data.writeBigUInt64LE(amount, 64);
  surfnet.setAccount(
    address.toBase58(),
    Number(controlledLamports),
    data,
    account.owner.toBase58(),
  );
}

async function shiftMeteoraActiveId(
  surfnet: Surfnet,
  connection: Connection,
  address: PublicKey,
  driftBins: number,
): Promise<void> {
  if (driftBins === 0) return;
  const account = await connection.getAccountInfo(address, "processed");
  if (!account) throw new Error("controlled Meteora pair was not found");
  const data = Buffer.from(account.data);
  const current = data.readInt32LE(METEORA_ACTIVE_ID_OFFSET);
  const shifted = current + driftBins;
  if (shifted < -0x8000_0000 || shifted > 0x7fff_ffff) {
    throw new Error("controlled Meteora active-id drift overflowed");
  }
  data.writeInt32LE(shifted, METEORA_ACTIVE_ID_OFFSET);
  surfnet.setAccount(
    address.toBase58(),
    account.lamports,
    data,
    account.owner.toBase58(),
  );
}

function childEnvironment(runtimeFixture: string): NodeJS.ProcessEnv {
  const child: NodeJS.ProcessEnv = {};
  for (const name of [
    "PATH",
    "HOME",
    "USER",
    "TMPDIR",
    "RUSTUP_HOME",
    "CARGO_HOME",
    "RUSTC_WRAPPER",
    "CARGO_TARGET_DIR",
    "TERM",
    "SURFPOOL_E2E_CU_LIMIT",
    "SURFPOOL_E2E_WITH_SENDER_TIP",
  ]) {
    if (process.env[name]) child[name] = process.env[name];
  }
  child.SURFPOOL_E2E_CHILD_GATE = "isolated-local-surfnet";
  child.SURFPOOL_E2E_RUNTIME_FIXTURE = runtimeFixture;
  return child;
}

async function run(): Promise<void> {
  currentStage = "configuration";
  if (process.env.SURFPOOL_E2E_ENABLED !== "true") {
    throw new Error("SURFPOOL_E2E_ENABLED=true is required");
  }
  const remoteRpcUrl =
    process.env.SURFPOOL_E2E_REMOTE_RPC_URL ?? required("SEARCHER_RPC_URL");
  const remote = new URL(remoteRpcUrl);
  if (remote.protocol !== "https:") {
    throw new Error("Surfpool remote datasource must use HTTPS");
  }
  const executorSoPath = required("SURFPOOL_EXECUTOR_SO_PATH");
  verifyExecutorArtifact(executorSoPath);
  const targetMint = new PublicKey(required("SURFPOOL_TARGET_MINT"));
  const pumpPoolAddress = new PublicKey(required("SURFPOOL_PUMP_POOL"));
  const meteoraPoolAddress = new PublicKey(required("SURFPOOL_METEORA_POOL"));
  const legacyAtaProbeMint = new PublicKey(
    required("SURFPOOL_LEGACY_ATA_PROBE_MINT"),
  );
  const token2022AtaProbeMint = new PublicKey(
    required("SURFPOOL_TOKEN_2022_ATA_PROBE_MINT"),
  );
  const scenario = scenarioFromEnvironment();
  const activeIdDriftBins = boundedActiveIdDrift();
  if (activeIdDriftBins !== 0 && !scenario.startsWith("best")) {
    throw new Error(
      "active-id drift fixture requires a best-direction scenario",
    );
  }
  const wsolAmountIn = positiveSafeInteger("SURFPOOL_WSOL_INPUT", "1000000");
  const minWsolAmountIn = positiveSafeInteger(
    "SURFPOOL_DYNAMIC_MIN_WSOL_INPUT",
    "5000000",
  );
  const maxWsolAmountIn = positiveSafeInteger(
    "SURFPOOL_DYNAMIC_MAX_WSOL_INPUT",
    "250000000",
  );
  if (maxWsolAmountIn < minWsolAmountIn) {
    throw new Error(
      "SURFPOOL_DYNAMIC_MAX_WSOL_INPUT must not be below SURFPOOL_DYNAMIC_MIN_WSOL_INPUT",
    );
  }
  const minProfitLamports = positiveSafeInteger("SURFPOOL_MIN_PROFIT", "1");
  const temporaryDirectory = mkdtempSync(join(tmpdir(), "sol-arb-surfpool-"));
  let surfnet: Surfnet | undefined;
  try {
    currentStage = "surfpool-start";
    const payer = Surfnet.newKeypair();
    const trader = Keypair.fromSecretKey(Uint8Array.from(payer.secretKey));
    surfnet = Surfnet.startWithConfig({
      remoteRpcUrl,
      blockProductionMode: "transaction",
      payerSecretKey: Array.from(trader.secretKey),
      airdropSol: 100_000_000_000,
    });
    surfnet.deploy({
      programId: EXECUTOR_PROGRAM_ID.toBase58(),
      soPath: executorSoPath,
      idlPath: resolve("idl/sol_arb_executor.json"),
    });
    const connection = new Connection(surfnet.rpcUrl, "processed");
    currentStage = "pump-state-load";
    const pumpProgram = getPumpAmmProgram(connection);
    const pumpPool = await pumpProgram.account.pool.fetch(pumpPoolAddress);
    const pumpGlobal =
      await pumpProgram.account.globalConfig.fetch(GLOBAL_CONFIG_PDA);
    if (
      !pumpPool.baseMint.equals(targetMint) ||
      !pumpPool.quoteMint.equals(NATIVE_MINT)
    ) {
      throw new Error(
        "Pump pool does not match the requested target/WSOL market",
      );
    }
    const mintAccount = await connection.getAccountInfo(
      targetMint,
      "processed",
    );
    if (!mintAccount) throw new Error("target mint was not found");
    const targetTokenProgram = mintAccount.owner;
    if (
      !targetTokenProgram.equals(TOKEN_PROGRAM_ID) &&
      !targetTokenProgram.equals(TOKEN_2022_PROGRAM_ID)
    ) {
      throw new Error("target mint uses an unsupported token program");
    }
    const legacyProbeMint = await connection.getAccountInfo(
      legacyAtaProbeMint,
      "processed",
    );
    if (!legacyProbeMint?.owner.equals(TOKEN_PROGRAM_ID)) {
      throw new Error("legacy ATA probe mint is unavailable or incompatible");
    }
    const token2022ProbeMint = await connection.getAccountInfo(
      token2022AtaProbeMint,
      "processed",
    );
    if (!token2022ProbeMint?.owner.equals(TOKEN_2022_PROGRAM_ID)) {
      throw new Error(
        "Token-2022 ATA probe mint is unavailable or incompatible",
      );
    }
    currentStage = "local-token-setup";
    surfnet.fundToken(
      trader.publicKey.toBase58(),
      NATIVE_MINT.toBase58(),
      2_000_000_000,
    );
    const userWsol = new PublicKey(
      surfnet.getAta(trader.publicKey.toBase58(), NATIVE_MINT.toBase58()),
    );
    const userTarget = new PublicKey(
      surfnet.getAta(
        trader.publicKey.toBase58(),
        targetMint.toBase58(),
        targetTokenProgram.toBase58(),
      ),
    );
    const pumpUserVolumeAccumulator = userVolumeAccumulatorPda(
      trader.publicKey,
      PUMP_AMM_PROGRAM_ID,
    );
    if (pumpPool.isCashbackCoin) {
      const encoded = await pumpProgram.coder.accounts.encode(
        "userVolumeAccumulator",
        {
          user: trader.publicKey,
          needsClaim: false,
          totalUnclaimedTokens: new BN(0),
          totalClaimedTokens: new BN(0),
          currentSolVolume: new BN(0),
          lastUpdateTimestamp: new BN(0),
          hasTotalClaimedTokens: false,
          cashbackEarned: new BN(0),
          totalCashbackClaimed: new BN(0),
        },
      );
      const data = Buffer.alloc(137);
      encoded.copy(data);
      surfnet.setAccount(
        pumpUserVolumeAccumulator.toBase58(),
        2_000_000,
        data,
        PUMP_AMM_PROGRAM_ID.toBase58(),
      );
    }
    if (await connection.getAccountInfo(userTarget, "processed")) {
      throw new Error("target ATA fixture must begin absent");
    }

    currentStage = "meteora-state-load";
    const dlmm = await DLMM.create(connection, meteoraPoolAddress);
    const targetIsX = dlmm.lbPair.tokenXMint.equals(targetMint);
    const otherMint = targetIsX
      ? dlmm.lbPair.tokenYMint
      : dlmm.lbPair.tokenXMint;
    if (!otherMint.equals(NATIVE_MINT)) {
      throw new Error(
        "Meteora pool does not match the requested target/WSOL market",
      );
    }
    const forwardArrays = await dlmm.getBinArrayForSwap(targetIsX, 2);
    const reverseArrays = await dlmm.getBinArrayForSwap(!targetIsX, 2);
    currentStage = `meteora-bin-array-selection-forward-${forwardArrays.length}-reverse-${reverseArrays.length}`;
    // CandidateUpdate is direction-neutral even when the Executor later uses a
    // fixed-direction compatibility mode. Keep the fixture's account coverage
    // identical across scenarios so candidate construction does not depend on
    // an accidental overlap between the current forward and reverse arrays.
    const selectedArrays = [
      ...new Map(
        [...forwardArrays, ...reverseArrays].map((array) => [
          array.publicKey.toBase58(),
          array,
        ]),
      ).values(),
    ];
    if (selectedArrays.length === 0 || selectedArrays.length > 4) {
      throw new Error(
        `scenario requires one to four unique Meteora bin arrays (selected ${selectedArrays.length})`,
      );
    }

    currentStage = "route-account-derivation";
    const protocolFeeRecipient = pumpGlobal.protocolFeeRecipients[0];
    const buybackFeeRecipient = pumpGlobal.buybackFeeRecipients[0];
    const creatorVault = ammCreatorVaultPda(pumpPool.coinCreator);
    const pumpFeeConfig = PublicKey.findProgramAddressSync(
      [Buffer.from("fee_config"), PUMP_AMM_PROGRAM_ID.toBuffer()],
      PUMP_FEE_PROGRAM_ID,
    )[0];
    const routeAccounts: Record<string, PublicKey> = {
      trader: trader.publicKey,
      wsolMint: NATIVE_MINT,
      targetMint,
      userWsol,
      userTarget,
      wsolTokenProgram: TOKEN_PROGRAM_ID,
      targetTokenProgram,
      systemProgram: SystemProgram.programId,
      associatedTokenProgram: ASSOCIATED_TOKEN_PROGRAM_ID,
      pumpProgram: PUMP_AMM_PROGRAM_ID,
      pumpPool: pumpPoolAddress,
      pumpGlobalConfig: GLOBAL_CONFIG_PDA,
      pumpPoolBaseTokenAccount: pumpPool.poolBaseTokenAccount,
      pumpPoolQuoteTokenAccount: pumpPool.poolQuoteTokenAccount,
      pumpProtocolFeeRecipient: protocolFeeRecipient,
      pumpProtocolFeeRecipientTokenAccount: getAssociatedTokenAddressSync(
        NATIVE_MINT,
        protocolFeeRecipient,
        true,
      ),
      pumpEventAuthority: PUMP_AMM_EVENT_AUTHORITY_PDA,
      pumpCoinCreatorVaultAta: getAssociatedTokenAddressSync(
        NATIVE_MINT,
        creatorVault,
        true,
      ),
      pumpCoinCreatorVaultAuthority: creatorVault,
      pumpGlobalVolumeAccumulator: AMM_GLOBAL_VOLUME_ACCUMULATOR_PDA,
      pumpUserVolumeAccumulator,
      pumpUserVolumeAccumulatorWsolAta: getAssociatedTokenAddressSync(
        NATIVE_MINT,
        pumpUserVolumeAccumulator,
        true,
      ),
      pumpFeeConfig,
      pumpFeeProgram: PUMP_FEE_PROGRAM_ID,
      pumpPoolV2: poolV2Pda(targetMint),
      pumpBuybackFeeRecipient: buybackFeeRecipient,
      pumpBuybackFeeRecipientTokenAccount: getAssociatedTokenAddressSync(
        NATIVE_MINT,
        buybackFeeRecipient,
        true,
      ),
      meteoraProgram: METEORA_PROGRAM_ID,
      meteoraLbPair: meteoraPoolAddress,
      meteoraBinArrayBitmapExtension:
        dlmm.binArrayBitmapExtension?.publicKey ?? METEORA_PROGRAM_ID,
      meteoraReserveX: dlmm.lbPair.reserveX,
      meteoraReserveY: dlmm.lbPair.reserveY,
      meteoraOracle: dlmm.lbPair.oracle,
      meteoraHostFeeIn: METEORA_PROGRAM_ID,
      memoProgram: MEMO_PROGRAM_ID,
      meteoraEventAuthority: deriveEventAuthority(METEORA_PROGRAM_ID)[0],
    };
    currentStage = "deterministic-price-fixture";
    const quoteVault = await connection.getAccountInfo(
      pumpPool.poolQuoteTokenAccount,
      "processed",
    );
    if (!quoteVault) throw new Error("Pump quote vault was not found");
    const currentQuoteAmount = quoteVault.data.readBigUInt64LE(64);
    if (scenario.endsWith("forward") && currentQuoteAmount < 2n) {
      throw new Error("Pump quote vault is too small for the forward fixture");
    }
    if (
      scenario.endsWith("reverse") &&
      currentQuoteAmount > 0xffff_ffff_ffff_ffffn / 4n
    ) {
      throw new Error("Pump quote vault is too large for the reverse fixture");
    }
    const controlledAmount = scenario.endsWith("forward")
      ? currentQuoteAmount / 2n
      : currentQuoteAmount * 4n;
    await setTokenAccountAmount(
      surfnet,
      connection,
      pumpPool.poolQuoteTokenAccount,
      controlledAmount,
    );
    currentStage = "lookup-table-setup";
    const lookupTable = await createLookupTable(connection, trader, [
      ...Object.values(routeAccounts),
      ...selectedArrays.map(({ publicKey }) => publicKey),
    ]);

    const walletPath = join(temporaryDirectory, "ephemeral-wallet.json");
    writeFileSync(walletPath, JSON.stringify(Array.from(trader.secretKey)), {
      mode: 0o600,
    });
    const bitmapAddress = dlmm.binArrayBitmapExtension?.publicKey;
    const runtimeFixture = {
      rpcUrl: surfnet.rpcUrl,
      walletPath,
      lookupTable: lookupTable.key.toBase58(),
      targetMint: targetMint.toBase58(),
      targetTokenProgram: targetTokenProgram.toBase58(),
      pumpPool: await captureAccount(connection, pumpPoolAddress),
      pumpGlobal: await captureAccount(connection, GLOBAL_CONFIG_PDA),
      meteoraPair: await captureAccount(connection, meteoraPoolAddress),
      meteoraBinArrays: await Promise.all(
        selectedArrays.map(({ publicKey }) =>
          captureAccount(connection, publicKey),
        ),
      ),
      meteoraBitmapExtension: bitmapAddress
        ? await captureAccount(connection, bitmapAddress)
        : null,
      executionMode: scenario.startsWith("best")
        ? "best-direction"
        : scenario === "fixed-forward"
          ? "pump-to-meteora"
          : "meteora-to-pump",
      amountSelectionMode: scenario.startsWith("best-dynamic")
        ? "dynamic"
        : "fixed",
      expectedFirstProgram: scenario.endsWith("forward")
        ? PUMP_AMM_PROGRAM_ID.toBase58()
        : METEORA_PROGRAM_ID.toBase58(),
      wsolAmountIn,
      minWsolAmountIn,
      maxWsolAmountIn,
      minProfitLamports,
      legacyAtaProbeMint: legacyAtaProbeMint.toBase58(),
      token2022AtaProbeMint: token2022AtaProbeMint.toBase58(),
      ataStatePath: join(temporaryDirectory, "ata-cache-state.json"),
    };
    currentStage = "covered-active-id-drift";
    await shiftMeteoraActiveId(
      surfnet,
      connection,
      meteoraPoolAddress,
      activeIdDriftBins,
    );
    const fixturePath = join(temporaryDirectory, "runtime-fixture.json");
    writeFileSync(fixturePath, JSON.stringify(runtimeFixture), { mode: 0o600 });
    currentStage = "rust-e2e-child";
    for (const testName of [
      "missing_ata_preparation_to_simulation",
      "material_event_to_trigger_feed_simulation",
      "real_protocol_candidate_to_atomic_execution",
    ]) {
      const child = spawnSync(
        "cargo",
        [
          "test",
          "-p",
          "sol-arb-surfpool-e2e",
          "--test",
          "e2e",
          testName,
          "--",
          "--ignored",
          "--exact",
          "--nocapture",
        ],
        {
          cwd: resolve("."),
          env: childEnvironment(fixturePath),
          stdio: "inherit",
        },
      );
      if (child.status !== 0) {
        throw new Error(`Rust Surfpool E2E child failed: ${testName}`);
      }
    }
  } finally {
    surfnet?.stop();
    rmSync(temporaryDirectory, { recursive: true, force: true });
  }
}

run().then(
  () => process.exit(0),
  (error: unknown) => {
    console.error(
      `Surfpool E2E failed at stage ${currentStage} (${safeErrorCategory(error)}): ${safeErrorSummary(error)}`,
    );
    process.exit(1);
  },
);
