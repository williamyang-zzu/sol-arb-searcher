//! Executor account derivation, validation, and deterministic ordering.

use std::str::FromStr;

use arb_contracts::{Address, CandidateUpdate};
use solana_instruction::AccountMeta;
use solana_pubkey::Pubkey;

pub const FIXED_ACCOUNT_COUNT: usize = 36;

/// Wallet-side prerequisites, independent of a fully materialized market route.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TraderAccounts {
    pub user_wsol: Pubkey,
    pub user_target: Pubkey,
    pub volume: Pubkey,
    pub cashback_wsol: Pubkey,
}

impl TraderAccounts {
    #[must_use]
    pub fn derive(trader: Pubkey, mint: Pubkey, token_program: Pubkey, ids: &ProgramIds) -> Self {
        let volume = pda(
            &[b"user_volume_accumulator", trader.as_ref()],
            ids.pump_program,
        );
        Self {
            user_wsol: associated_token_address(trader, ids.wsol_mint, ids.token_program, ids),
            user_target: associated_token_address(trader, mint, token_program, ids),
            volume,
            cashback_wsol: associated_token_address(volume, ids.wsol_mint, ids.token_program, ids),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProgramIds {
    pub executor: Pubkey,
    pub wsol_mint: Pubkey,
    pub token_program: Pubkey,
    pub system_program: Pubkey,
    pub associated_token_program: Pubkey,
    pub pump_program: Pubkey,
    pub pump_fee_program: Pubkey,
    pub meteora_program: Pubkey,
    pub memo_program: Pubkey,
}

impl Default for ProgramIds {
    fn default() -> Self {
        Self {
            executor: pubkey("RoroSC7cukdtr1WFantguWKcZ9KTwqjnMRJYo9EcL51"),
            wsol_mint: pubkey("So11111111111111111111111111111111111111112"),
            token_program: pubkey("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"),
            system_program: pubkey("11111111111111111111111111111111"),
            associated_token_program: pubkey("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL"),
            pump_program: pubkey("pAMMBay6oceH9fJKBRHGP5D4bD4sWpmSwMn52FMfXEA"),
            pump_fee_program: pubkey("pfeeUxB6jkeY1Hxd7CsFCAjcbHA9rWtchMGdZ6VojVZ"),
            meteora_program: pubkey("LBUZKhRxPF3XUpBCjp4YzTKgLccjZhTSDM9YuVaPwxo"),
            memo_program: pubkey("MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr"),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExecutorAccounts {
    pub trader: Pubkey,
    pub target_mint: Pubkey,
    pub user_wsol: Pubkey,
    pub user_target: Pubkey,
    pub target_token_program: Pubkey,
    pub pump_pool: Pubkey,
    pub pump_global_config: Pubkey,
    pub pump_base_vault: Pubkey,
    pub pump_quote_vault: Pubkey,
    pub pump_protocol_fee_recipient: Pubkey,
    pub pump_protocol_fee_recipient_token_account: Pubkey,
    pub pump_event_authority: Pubkey,
    pub pump_coin_creator_vault_ata: Pubkey,
    pub pump_coin_creator_vault_authority: Pubkey,
    pub pump_global_volume_accumulator: Pubkey,
    pub pump_user_volume_accumulator: Pubkey,
    pub pump_user_volume_accumulator_wsol_ata: Pubkey,
    pub pump_fee_config: Pubkey,
    pub pump_pool_v2: Pubkey,
    pub pump_buyback_fee_recipient: Pubkey,
    pub pump_buyback_fee_recipient_token_account: Pubkey,
    pub meteora_pool: Pubkey,
    pub meteora_bitmap_extension: Pubkey,
    pub meteora_reserve_x: Pubkey,
    pub meteora_reserve_y: Pubkey,
    pub meteora_oracle: Pubkey,
    pub meteora_event_authority: Pubkey,
    pub bin_arrays: Vec<Pubkey>,
}

impl ExecutorAccounts {
    #[must_use]
    pub fn derive(trader: Pubkey, candidate: &CandidateUpdate, ids: &ProgramIds) -> Self {
        let target_mint = to_pubkey(candidate.key.target_mint);
        let target_token_program = to_pubkey(candidate.market.target_token_program);
        let protocol_recipient = to_pubkey(candidate.market.pump_protocol_fee_recipient);
        let buyback_recipient = to_pubkey(candidate.market.pump_buyback_fee_recipient);
        let coin_creator = to_pubkey(candidate.market.pump_coin_creator);
        let creator_vault = pda(&[b"creator_vault", coin_creator.as_ref()], ids.pump_program);
        let user_volume = pda(
            &[b"user_volume_accumulator", trader.as_ref()],
            ids.pump_program,
        );
        Self {
            trader,
            target_mint,
            user_wsol: associated_token_address(trader, ids.wsol_mint, ids.token_program, ids),
            user_target: associated_token_address(trader, target_mint, target_token_program, ids),
            target_token_program,
            pump_pool: to_pubkey(candidate.key.pump_pool),
            pump_global_config: to_pubkey(candidate.market.pump_global_config),
            pump_base_vault: to_pubkey(candidate.market.pump_base_vault),
            pump_quote_vault: to_pubkey(candidate.market.pump_quote_vault),
            pump_protocol_fee_recipient: protocol_recipient,
            pump_protocol_fee_recipient_token_account: associated_token_address(
                protocol_recipient,
                ids.wsol_mint,
                ids.token_program,
                ids,
            ),
            pump_event_authority: pda(&[b"__event_authority"], ids.pump_program),
            pump_coin_creator_vault_ata: associated_token_address(
                creator_vault,
                ids.wsol_mint,
                ids.token_program,
                ids,
            ),
            pump_coin_creator_vault_authority: creator_vault,
            pump_global_volume_accumulator: pda(&[b"global_volume_accumulator"], ids.pump_program),
            pump_user_volume_accumulator: user_volume,
            pump_user_volume_accumulator_wsol_ata: associated_token_address(
                user_volume,
                ids.wsol_mint,
                ids.token_program,
                ids,
            ),
            pump_fee_config: pda(
                &[b"fee_config", ids.pump_program.as_ref()],
                ids.pump_fee_program,
            ),
            pump_pool_v2: pda(&[b"pool-v2", target_mint.as_ref()], ids.pump_program),
            pump_buyback_fee_recipient: buyback_recipient,
            pump_buyback_fee_recipient_token_account: associated_token_address(
                buyback_recipient,
                ids.wsol_mint,
                ids.token_program,
                ids,
            ),
            meteora_pool: to_pubkey(candidate.key.meteora_pool),
            meteora_bitmap_extension: candidate
                .market
                .meteora_bitmap_extension
                .map_or(ids.meteora_program, to_pubkey),
            meteora_reserve_x: to_pubkey(candidate.market.meteora_reserve_x),
            meteora_reserve_y: to_pubkey(candidate.market.meteora_reserve_y),
            meteora_oracle: to_pubkey(candidate.market.meteora_oracle),
            meteora_event_authority: pda(&[b"__event_authority"], ids.meteora_program),
            bin_arrays: candidate
                .market
                .meteora_bin_arrays
                .iter()
                .copied()
                .map(to_pubkey)
                .collect(),
        }
    }

    #[must_use]
    pub fn metas(&self, ids: &ProgramIds) -> Vec<AccountMeta> {
        let mut metas = vec![
            AccountMeta::new(self.trader, true),
            AccountMeta::new_readonly(ids.wsol_mint, false),
            AccountMeta::new_readonly(self.target_mint, false),
            AccountMeta::new(self.user_wsol, false),
            AccountMeta::new(self.user_target, false),
            AccountMeta::new_readonly(ids.token_program, false),
            AccountMeta::new_readonly(self.target_token_program, false),
            AccountMeta::new_readonly(ids.system_program, false),
            AccountMeta::new_readonly(ids.associated_token_program, false),
            AccountMeta::new_readonly(ids.pump_program, false),
            AccountMeta::new(self.pump_pool, false),
            AccountMeta::new_readonly(self.pump_global_config, false),
            AccountMeta::new(self.pump_base_vault, false),
            AccountMeta::new(self.pump_quote_vault, false),
            AccountMeta::new_readonly(self.pump_protocol_fee_recipient, false),
            AccountMeta::new(self.pump_protocol_fee_recipient_token_account, false),
            AccountMeta::new_readonly(self.pump_event_authority, false),
            AccountMeta::new(self.pump_coin_creator_vault_ata, false),
            AccountMeta::new_readonly(self.pump_coin_creator_vault_authority, false),
            AccountMeta::new_readonly(self.pump_global_volume_accumulator, false),
            AccountMeta::new(self.pump_user_volume_accumulator, false),
            AccountMeta::new(self.pump_user_volume_accumulator_wsol_ata, false),
            AccountMeta::new_readonly(self.pump_fee_config, false),
            AccountMeta::new_readonly(ids.pump_fee_program, false),
            AccountMeta::new_readonly(self.pump_pool_v2, false),
            AccountMeta::new_readonly(self.pump_buyback_fee_recipient, false),
            AccountMeta::new(self.pump_buyback_fee_recipient_token_account, false),
            AccountMeta::new_readonly(ids.meteora_program, false),
            AccountMeta::new(self.meteora_pool, false),
            AccountMeta::new(self.meteora_bitmap_extension, false),
            AccountMeta::new(self.meteora_reserve_x, false),
            AccountMeta::new(self.meteora_reserve_y, false),
            AccountMeta::new(self.meteora_oracle, false),
            AccountMeta::new(ids.meteora_program, false),
            AccountMeta::new_readonly(ids.memo_program, false),
            AccountMeta::new_readonly(self.meteora_event_authority, false),
        ];
        debug_assert_eq!(metas.len(), FIXED_ACCOUNT_COUNT);
        metas.extend(
            self.bin_arrays
                .iter()
                .copied()
                .map(|key| AccountMeta::new(key, false)),
        );
        metas
    }
}

#[must_use]
pub fn to_pubkey(address: Address) -> Pubkey {
    Pubkey::new_from_array(address.to_bytes())
}

fn associated_token_address(
    owner: Pubkey,
    mint: Pubkey,
    token_program: Pubkey,
    ids: &ProgramIds,
) -> Pubkey {
    pda(
        &[owner.as_ref(), token_program.as_ref(), mint.as_ref()],
        ids.associated_token_program,
    )
}

fn pda(seeds: &[&[u8]], program: Pubkey) -> Pubkey {
    Pubkey::find_program_address(seeds, &program).0
}

fn pubkey(value: &str) -> Pubkey {
    Pubkey::from_str(value).expect("pinned public key must be valid")
}
