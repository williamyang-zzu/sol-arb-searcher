//! Typed client boundary for the pinned on-chain executor ABI.

pub mod accounts;
pub mod instruction;
pub mod transaction;

#[cfg(test)]
mod tests {
    use arb_contracts::{
        Address, CandidateKey, CandidateUpdate, ExecutionMode, ExecutionProfileId,
        MarketExecutionContext, SnapshotRef,
    };
    use solana_pubkey::Pubkey;

    use crate::{
        accounts::{ExecutorAccounts, ProgramIds, FIXED_ACCOUNT_COUNT},
        instruction::{
            build_instruction, DynamicExecutionArgs, ExecutionArgs, FixedExecutionArgs,
            EXECUTE_BEST_DIRECTION_DISCRIMINATOR, EXECUTE_BEST_DIRECTION_DYNAMIC_DISCRIMINATOR,
        },
    };

    fn update() -> CandidateUpdate {
        let key = CandidateKey {
            target_mint: Address::new([1; 32]),
            pump_pool: Address::new([2; 32]),
            meteora_pool: Address::new([3; 32]),
        };
        CandidateUpdate {
            candidate_id: key.id(),
            candidate_version: 1,
            execution_profile_id: ExecutionProfileId(1),
            key,
            snapshot: SnapshotRef {
                source_slot: 100,
                version: 1,
                observed_at_unix_ms: 1,
            },
            valid_until_slot: 132,
            market: MarketExecutionContext {
                target_token_program: Address::new([4; 32]),
                pump_is_cashback_coin: true,
                pump_global_config: Address::new([5; 32]),
                pump_base_vault: Address::new([6; 32]),
                pump_quote_vault: Address::new([7; 32]),
                pump_protocol_fee_recipient: Address::new([8; 32]),
                pump_buyback_fee_recipient: Address::new([9; 32]),
                pump_coin_creator: Address::new([10; 32]),
                meteora_bitmap_extension: None,
                meteora_reserve_x: Address::new([11; 32]),
                meteora_reserve_y: Address::new([12; 32]),
                meteora_oracle: Address::new([13; 32]),
                meteora_bin_arrays: vec![Address::new([14; 32]), Address::new([15; 32])],
            },
        }
    }

    #[test]
    fn wallet_prerequisite_derivation_matches_full_route_for_both_token_programs() {
        let ids = ProgramIds::default();
        let trader = Pubkey::new_from_array([21; 32]);
        for program in [
            ids.token_program,
            "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb"
                .parse()
                .unwrap(),
        ] {
            for cashback in [false, true] {
                let mut route = update();
                route.market.target_token_program = Address::new(program.to_bytes());
                route.market.pump_is_cashback_coin = cashback;
                let full = ExecutorAccounts::derive(trader, &route, &ids);
                let wallet = crate::accounts::TraderAccounts::derive(
                    trader,
                    full.target_mint,
                    program,
                    &ids,
                );
                assert_eq!(wallet.user_wsol, full.user_wsol);
                assert_eq!(wallet.user_target, full.user_target);
                assert_eq!(wallet.volume, full.pump_user_volume_accumulator);
                assert_eq!(
                    wallet.cashback_wsol,
                    full.pump_user_volume_accumulator_wsol_ata
                );
            }
        }
    }

    #[test]
    fn best_direction_matches_pinned_discriminator_and_account_shape() {
        let program_ids = ProgramIds::default();
        let accounts =
            ExecutorAccounts::derive(Pubkey::new_from_array([21; 32]), &update(), &program_ids);
        let instruction = build_instruction(
            ExecutionMode::BestDirection,
            ExecutionArgs::Fixed(FixedExecutionArgs {
                wsol_amount_in: 5_000_000,
                min_profit_lamports: 10_000,
            }),
            &accounts,
            &program_ids,
        )
        .unwrap();
        assert_eq!(
            &instruction.data[..8],
            &EXECUTE_BEST_DIRECTION_DISCRIMINATOR
        );
        assert_eq!(instruction.data.len(), 24);
        assert_eq!(instruction.accounts.len(), FIXED_ACCOUNT_COUNT + 2);
        assert!(instruction.accounts[0].is_signer);
        assert!(instruction.accounts[0].is_writable);
        assert!(instruction.accounts[FIXED_ACCOUNT_COUNT].is_writable);
    }

    #[test]
    fn cashback_accounts_are_distinct_and_writable() {
        let program_ids = ProgramIds::default();
        let accounts =
            ExecutorAccounts::derive(Pubkey::new_from_array([21; 32]), &update(), &program_ids);
        let metas = accounts.metas(&program_ids);
        assert_ne!(metas[20].pubkey, metas[21].pubkey);
        assert!(metas[20].is_writable);
        assert!(metas[21].is_writable);
    }

    #[test]
    fn instruction_flags_and_discriminators_match_pinned_idl() {
        let idl: serde_json::Value =
            serde_json::from_str(include_str!("../../../idl/sol_arb_executor.json")).unwrap();
        let program_ids = ProgramIds::default();
        let accounts =
            ExecutorAccounts::derive(Pubkey::new_from_array([21; 32]), &update(), &program_ids);
        for (name, mode) in [
            ("execute_best_direction", ExecutionMode::BestDirection),
            ("execute_pump_to_meteora", ExecutionMode::PumpToMeteora),
            ("execute_meteora_to_pump", ExecutionMode::MeteoraToPump),
        ] {
            let pinned = idl["instructions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|instruction| instruction["name"] == name)
                .unwrap();
            let built = build_instruction(
                mode,
                ExecutionArgs::Fixed(FixedExecutionArgs {
                    wsol_amount_in: 1,
                    min_profit_lamports: 2,
                }),
                &accounts,
                &program_ids,
            )
            .unwrap();
            let discriminator: Vec<u8> = pinned["discriminator"]
                .as_array()
                .unwrap()
                .iter()
                .map(|value| u8::try_from(value.as_u64().unwrap()).unwrap())
                .collect();
            assert_eq!(&built.data[..8], discriminator);
            let pinned_accounts = pinned["accounts"].as_array().unwrap();
            assert_eq!(pinned_accounts.len(), FIXED_ACCOUNT_COUNT);
            for (meta, pinned_account) in built.accounts.iter().zip(pinned_accounts) {
                assert_eq!(
                    meta.is_signer,
                    pinned_account["signer"].as_bool().unwrap_or(false)
                );
                assert_eq!(
                    meta.is_writable,
                    pinned_account["writable"].as_bool().unwrap_or(false)
                );
            }
        }
    }

    #[test]
    fn dynamic_best_direction_matches_pinned_idl() {
        let program_ids = ProgramIds::default();
        let accounts =
            ExecutorAccounts::derive(Pubkey::new_from_array([21; 32]), &update(), &program_ids);
        let instruction = build_instruction(
            ExecutionMode::BestDirection,
            ExecutionArgs::Dynamic(DynamicExecutionArgs {
                min_wsol_amount_in: 5_000_000,
                max_wsol_amount_in: 250_000_000,
                min_profit_lamports: 10_000,
            }),
            &accounts,
            &program_ids,
        )
        .unwrap();
        assert_eq!(
            &instruction.data[..8],
            &EXECUTE_BEST_DIRECTION_DYNAMIC_DISCRIMINATOR
        );
        assert_eq!(instruction.data.len(), 32);
        assert_eq!(instruction.accounts.len(), FIXED_ACCOUNT_COUNT + 2);
    }

    #[test]
    fn dynamic_amount_rejects_fixed_direction_modes() {
        let program_ids = ProgramIds::default();
        let accounts =
            ExecutorAccounts::derive(Pubkey::new_from_array([21; 32]), &update(), &program_ids);
        let error = build_instruction(
            ExecutionMode::PumpToMeteora,
            ExecutionArgs::Dynamic(DynamicExecutionArgs {
                min_wsol_amount_in: 5_000_000,
                max_wsol_amount_in: 250_000_000,
                min_profit_lamports: 10_000,
            }),
            &accounts,
            &program_ids,
        )
        .unwrap_err();
        assert!(error
            .to_string()
            .contains("requires best-direction execution"));
    }
}
