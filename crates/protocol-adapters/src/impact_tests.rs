use super::*;

fn address(byte: u8) -> Address {
    Address::new([byte; 32])
}
fn account(address: Address, owner: Address, size: usize) -> AccountSnapshot {
    AccountSnapshot {
        address,
        owner,
        slot: 90,
        local_sequence: 0,
        data: vec![0; size],
    }
}
fn put_address(data: &mut [u8], offset: usize, value: Address) {
    data[offset..offset + 32].copy_from_slice(&value.to_bytes());
}
fn put_u64(data: &mut [u8], offset: usize, value: u64) {
    data[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}
fn mint(address: Address) -> AccountSnapshot {
    let mut a = account(address, token::legacy_program_id(), 82);
    a.data[45] = 1;
    put_u64(&mut a.data, 36, 1_000_000_000);
    a
}
fn vault(address: Address, mint: Address, owner: Address, amount: u64) -> AccountSnapshot {
    let mut a = account(address, token::legacy_program_id(), 165);
    put_address(&mut a.data, 0, mint);
    put_address(&mut a.data, 32, owner);
    put_u64(&mut a.data, 64, amount);
    a.data[108] = 1;
    a
}

fn pump_fixture(
    discriminator: [u8; 8],
    amount: u64,
    limit: u64,
) -> (SwapIntent, Vec<AccountSnapshot>) {
    let keys = (0..23).map(|b| address(b + 1)).collect::<Vec<_>>();
    let mut keys = keys;
    keys[2] = Address::new(
        Pubkey::find_program_address(
            &[b"global_config"],
            &Pubkey::new_from_array(pump::program_id().to_bytes()),
        )
        .0
        .to_bytes(),
    );
    keys[4] = wsol();
    keys[11] = token::legacy_program_id();
    keys[12] = token::legacy_program_id();
    let fee_index = if discriminator == PUMP_SELL { 19 } else { 21 };
    let fee_program: Address = "pfeeUxB6jkeY1Hxd7CsFCAjcbHA9rWtchMGdZ6VojVZ"
        .parse()
        .unwrap();
    keys[fee_index + 1] = fee_program;
    keys[fee_index] = Address::new(
        Pubkey::find_program_address(
            &[b"fee_config", &pump::program_id().to_bytes()],
            &Pubkey::new_from_array(fee_program.to_bytes()),
        )
        .0
        .to_bytes(),
    );
    let mut data = discriminator.to_vec();
    data.extend_from_slice(&amount.to_le_bytes());
    data.extend_from_slice(&limit.to_le_bytes());
    if discriminator != PUMP_SELL {
        data.push(0);
    }
    let intent = SwapIntent::decode(pump::program_id(), keys.clone(), &data).unwrap();
    let mut pool = account(keys[0], pump::program_id(), pump::POOL_PREFIX_LEN);
    pool.data[..8].copy_from_slice(&pump::POOL_DISCRIMINATOR);
    for (offset, value) in [
        (43, keys[3]),
        (75, wsol()),
        (139, keys[7]),
        (171, keys[8]),
        (211, address(99)),
    ] {
        put_address(&mut pool.data, offset, value);
    }
    let mut global = account(keys[2], pump::program_id(), pump::GLOBAL_CONFIG_PREFIX_LEN);
    global.data[..8].copy_from_slice(&pump::GLOBAL_CONFIG_DISCRIMINATOR);
    for (offset, fee) in [(40, 30), (48, 20), (313, 10)] {
        put_u64(&mut global.data, offset, fee);
    }
    let mut fees = account(keys[fee_index], fee_program, 69);
    fees.data[..8].copy_from_slice(&[143, 52, 146, 187, 219, 123, 76, 155]);
    for (offset, fee) in [(41, 30), (49, 20), (57, 10)] {
        put_u64(&mut fees.data, offset, fee);
    }
    (
        intent,
        vec![
            pool,
            global,
            mint(keys[3]),
            vault(keys[7], keys[3], keys[0], 1_000_000_000),
            vault(keys[8], wsol(), keys[0], 1_000_000_000),
            fees,
        ],
    )
}

#[test]
fn pump_both_buy_methods_and_sell_use_vault_deltas_not_user_fee_averages() {
    for (disc, amount, limit, buy) in [
        (PUMP_BUY_EXACT_QUOTE, 100_000_000, 1, true),
        (PUMP_BUY, 90_000_000, 200_000_000, true),
        (PUMP_SELL, 100_000_000, 1, false),
    ] {
        let (intent, accounts) = pump_fixture(disc, amount, limit);
        let impact = intent.predict(&accounts, 0, 256).unwrap();
        assert_eq!(impact.is_buy, buy);
        let ImpactMovement::Pump {
            kind,
            base_amount,
            quote_vault_delta,
            pre_base,
            pre_quote,
            virtual_quote,
        } = impact.movement
        else {
            panic!("wrong movement");
        };
        assert_eq!(pre_base, 1_000_000_000);
        assert_eq!(pre_quote, 1_000_000_000);
        assert_eq!(virtual_quote, 0);
        assert_eq!(kind == pump::PumpSwapKind::Buy, buy);
        assert!(base_amount > 0);
        if buy {
            assert!(quote_vault_delta < impact.quote_lamports);
        } else {
            assert!(quote_vault_delta > impact.quote_lamports);
        }
    }
}

#[test]
fn pump_slippage_wrong_owners_and_transfer_extensions_are_unknown() {
    let (mut intent, mut accounts) = pump_fixture(PUMP_BUY_EXACT_QUOTE, 100_000_000, u64::MAX);
    assert!(matches!(
        intent.predict(&accounts, 0, 256),
        Err(ImpactError::Arithmetic)
    ));
    intent.limit = 1;
    accounts[2].owner = address(77);
    assert!(matches!(
        intent.predict(&accounts, 0, 256),
        Err(ImpactError::Unsupported)
    ));
    accounts[2].owner = token::token_2022_program_id();
    accounts[2].data.resize(170, 0);
    accounts[2].data[165] = 1;
    accounts[2].data[166..168].copy_from_slice(&1_u16.to_le_bytes());
    assert!(matches!(
        intent.predict(&accounts, 0, 256),
        Err(ImpactError::Unsupported)
    ));
}

fn meteora_fixture(start: i32, swap_for_y: bool) -> (SwapIntent, Vec<AccountSnapshot>) {
    let pool = address(1);
    let target = address(2);
    let index = meteora::bin_array_index(start);
    let array_address = meteora::bin_array_address(pool, index);
    let mut keys = (0..17).map(|b| address(b + 1)).collect::<Vec<_>>();
    keys[0] = pool;
    keys[1] = meteora::program_id();
    keys[6] = target;
    keys[7] = wsol();
    keys[11] = token::legacy_program_id();
    keys[12] = token::legacy_program_id();
    keys[16] = array_address;
    let input_mint = if swap_for_y { target } else { wsol() };
    keys[4] = Address::new(
        Pubkey::find_program_address(
            &[
                &keys[10].to_bytes(),
                &token::legacy_program_id().to_bytes(),
                &input_mint.to_bytes(),
            ],
            &"ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL"
                .parse()
                .unwrap(),
        )
        .0
        .to_bytes(),
    );
    let mut data = METEORA_SWAP2.to_vec();
    data.extend_from_slice(&50_u64.to_le_bytes());
    data.extend_from_slice(&1_u64.to_le_bytes());
    data.extend_from_slice(&0_u32.to_le_bytes());
    let intent = SwapIntent::decode(meteora::program_id(), keys.clone(), &data).unwrap();
    let mut pair = account(pool, meteora::program_id(), meteora::LB_PAIR_PREFIX_LEN);
    pair.data[..8].copy_from_slice(&meteora::LB_PAIR_DISCRIMINATOR);
    pair.data[76..80].copy_from_slice(&start.to_le_bytes());
    pair.data[80..82].copy_from_slice(&100_u16.to_le_bytes());
    pair.data[20..24].copy_from_slice(&u32::MAX.to_le_bytes());
    for (offset, value) in [(88, target), (120, wsol()), (152, keys[2]), (184, keys[3])] {
        put_address(&mut pair.data, offset, value);
    }
    let bit = usize::try_from(index + 512).unwrap();
    let offset = 584 + (bit / 64) * 8;
    put_u64(&mut pair.data, offset, 1_u64 << (bit % 64));
    let mut array = account(
        array_address,
        meteora::program_id(),
        meteora::BIN_ARRAY_ACCOUNT_LEN,
    );
    array.data[..8].copy_from_slice(&meteora::BIN_ARRAY_DISCRIMINATOR);
    array.data[8..16].copy_from_slice(&index.to_le_bytes());
    put_address(&mut array.data, 24, pool);
    for i in 0..70 {
        let offset = 56 + i * 144;
        put_u64(&mut array.data, offset, 1_000);
        put_u64(&mut array.data, offset + 8, 1_000);
        array.data[offset + 16..offset + 32].copy_from_slice(&(1_u128 << 64).to_le_bytes());
    }
    let input_mint = if swap_for_y { target } else { wsol() };
    (
        intent,
        vec![
            pair,
            vault(keys[4], input_mint, address(88), 1_000),
            mint(target),
            mint(wsol()),
            array,
            vault(keys[2], target, pool, 1_000_000),
            vault(keys[3], wsol(), pool, 1_000_000),
        ],
    )
}

#[test]
fn meteora_both_directions_and_negative_array_full_fill() {
    for start in [-1, 0, 69, 70] {
        for forward in [false, true] {
            let (intent, accounts) = meteora_fixture(start, forward);
            let impact = intent.predict(&accounts, 0, 256).unwrap();
            assert_eq!(impact.is_buy, !forward);
            assert_eq!(impact.quote_lamports, 50);
            let ImpactMovement::Meteora {
                start_bin, end_bin, ..
            } = impact.movement
            else {
                panic!("wrong venue");
            };
            assert_eq!(start_bin, start);
            assert_eq!(end_bin, start);
        }
    }
}

#[test]
fn meteora_budget_missing_array_and_insufficient_fill_never_guess_end_bin() {
    let (mut intent, mut accounts) = meteora_fixture(0, false);
    assert!(matches!(
        intent.predict(&accounts, 0, 0),
        Err(ImpactError::Coverage)
    ));
    accounts.remove(4); // Remove the BinArray explicitly; reserve proofs remain present.
    assert!(matches!(
        intent.predict(&accounts, 0, 256),
        Err(ImpactError::Coverage)
    ));
    let (_, mut accounts) = meteora_fixture(0, false);
    intent.amount = 75_000;
    assert!(intent.predict(&accounts, 0, 70).is_err());
    accounts[0].data[82] = 1;
    assert!(matches!(
        intent.predict(&accounts, 0, 256),
        Err(ImpactError::Unsupported)
    ));
}

#[test]
fn meteora_target_traversal_reuses_bins_and_requires_complete_fill() {
    let (mut intent, accounts) = meteora_fixture(0, false);
    intent.amount = 1500;
    let impact = intent.predict(&accounts, 0, 2).unwrap();
    assert!(matches!(
        impact.movement,
        ImpactMovement::Meteora {
            start_bin: 0,
            end_bin: 1,
            ..
        }
    ));
    assert_eq!(impact.quote_lamports, 1500);
    assert!(matches!(
        intent.predict(&accounts, 0, 1),
        Err(ImpactError::Coverage)
    ));
    // Swap2 limit-order output participates only on the protocol-defined side.
    let (intent, mut accounts) = meteora_fixture(0, false);
    let offset = 56;
    accounts[0].data[35] = 2; // function_type
    put_u64(&mut accounts[4].data, offset, 0);
    put_u64(&mut accounts[4].data, offset + 8, 0);
    put_u64(&mut accounts[4].data, offset + 112, 1000);
    accounts[4].data[offset + 140] = 1;
    assert!(intent.predict(&accounts, 0, 1).is_ok());
    accounts[4].data[offset + 140] = 0;
    assert!(intent.predict(&accounts, 0, 1).is_err());
}

#[test]
fn metadata_only_token2022_and_cashback_are_supported_but_transfer_fees_are_not() {
    let (mut intent, mut accounts) = pump_fixture(PUMP_BUY_EXACT_QUOTE, 100_000_000, 1);
    accounts[0].data[244] = 1; // cashback, not an input-transfer fee
    intent.accounts[11] = token::token_2022_program_id();
    accounts[2].owner = token::token_2022_program_id();
    accounts[2].data.resize(234, 0);
    accounts[2].data[165] = 1;
    accounts[2].data[166..168].copy_from_slice(&18_u16.to_le_bytes());
    accounts[2].data[168..170].copy_from_slice(&64_u16.to_le_bytes());
    accounts[3].owner = token::token_2022_program_id();
    accounts[3].data.resize(170, 0);
    accounts[3].data[165] = 2;
    accounts[3].data[166..168].copy_from_slice(&7_u16.to_le_bytes());
    assert!(intent.predict(&accounts, 0, 256).is_ok());
    accounts[2].data[166..168].copy_from_slice(&1_u16.to_le_bytes());
    assert!(matches!(
        intent.predict(&accounts, 0, 256),
        Err(ImpactError::Unsupported)
    ));
}

#[test]
fn wire_instruction_decoding_is_checked_against_vendored_idls() {
    for (idl, items) in [
        (
            include_str!("../../../idl/pump_amm.json"),
            vec![
                ("buy", PUMP_BUY),
                ("buy_exact_quote_in", PUMP_BUY_EXACT_QUOTE),
                ("sell", PUMP_SELL),
            ],
        ),
        (
            include_str!("../../../idl/meteora_dlmm.json"),
            vec![("swap", METEORA_SWAP), ("swap2", METEORA_SWAP2)],
        ),
    ] {
        let idl: serde_json::Value = serde_json::from_str(idl).unwrap();
        for (name, discriminator) in items {
            let item = idl["instructions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["name"] == name)
                .unwrap();
            assert_eq!(item["discriminator"], serde_json::json!(discriminator));
        }
    }
}

#[test]
fn meteora_pool_cache_does_not_depend_on_the_trader_and_non_ata_direction_is_unknown() {
    let (mut intent, accounts) = meteora_fixture(0, false);
    let dependencies = intent.dependencies();
    intent.accounts[10] = address(77);
    intent.accounts[4] = Address::new(
        Pubkey::find_program_address(
            &[
                &intent.accounts[10].to_bytes(),
                &token::legacy_program_id().to_bytes(),
                &wsol().to_bytes(),
            ],
            &"ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL"
                .parse()
                .unwrap(),
        )
        .0
        .to_bytes(),
    );
    assert_eq!(intent.dependencies(), dependencies);
    assert!(intent.predict(&accounts, 0, 256).is_ok());
    intent.accounts[4] = address(55);
    assert!(matches!(
        intent.predict(&accounts, 0, 256),
        Err(ImpactError::Unsupported)
    ));
}

#[test]
fn pump_exact_base_inverse_has_sdk_ceiling_rounding_without_an_extra_lamport() {
    let (intent, accounts) = pump_fixture(PUMP_BUY, 90_000_000, 200_000_000);
    let prediction = intent.predict(&accounts, 0, 256).unwrap();
    assert_eq!(prediction.quote_lamports, 99_494_508);
    assert!(matches!(
        prediction.movement,
        ImpactMovement::Pump {
            quote_vault_delta: 99_197_803,
            ..
        }
    ));
}

#[test]
fn quote_budget_prefilter_is_only_a_conclusive_bound_not_a_sell_quote() {
    for disc in [PUMP_BUY_EXACT_QUOTE, PUMP_BUY] {
        let (intent, _) = pump_fixture(disc, 100, 100);
        assert!(intent.quote_budget_below(101));
        assert!(!intent.quote_budget_below(100));
    }
    let (intent, _) = pump_fixture(PUMP_SELL, 100, 1);
    assert!(!intent.quote_budget_below(u64::MAX));
    let (buy, _) = meteora_fixture(0, false);
    assert!(buy.quote_budget_below(51));
    assert!(!buy.quote_budget_below(50));
    let (sell, _) = meteora_fixture(0, true);
    assert!(!sell.quote_budget_below(u64::MAX));
}

#[test]
fn proactive_pump_dependencies_match_pinned_global_and_instruction_pricing_keys() {
    for discriminator in [PUMP_SELL, PUMP_BUY, PUMP_BUY_EXACT_QUOTE] {
        let (intent, accounts) = pump_fixture(discriminator, 100, 1);
        let pool = pump::parse_pool(&accounts[0]).unwrap();
        let keys = pump_prediction_dependencies(&pool);
        let global: Address = "ADyA8hdefvWN2dbGGWFotbzWxrAvLW83WG6QCVXvJKqw"
            .parse()
            .unwrap();
        assert!(keys.contains(&global));
        assert_eq!(keys.len(), 6);
        for key in intent
            .dependencies()
            .into_iter()
            .filter(|key| *key != intent.accounts[2])
        {
            assert!(keys.contains(&key));
        }
    }
}

#[test]
fn old_exact_quote_omitted_volume_preserves_intent_and_impact() {
    let (explicit, accounts) = pump_fixture(PUMP_BUY_EXACT_QUOTE, 100_000_000, 1);
    let mut bytes = PUMP_BUY_EXACT_QUOTE.to_vec();
    bytes.extend_from_slice(&explicit.amount.to_le_bytes());
    bytes.extend_from_slice(&explicit.limit.to_le_bytes());
    for tail in [vec![], vec![0], vec![1]] {
        let mut data = bytes.clone();
        data.extend(tail);
        let decoded =
            SwapIntent::decode(pump::program_id(), explicit.accounts.clone(), &data).unwrap();
        assert_eq!(decoded.amount, explicit.amount);
        assert_eq!(decoded.limit, explicit.limit);
        assert_eq!(decoded.dependencies(), explicit.dependencies());
        let expected = explicit.predict(&accounts, 0, 256).unwrap();
        let actual = decoded.predict(&accounts, 0, 256).unwrap();
        assert_eq!(actual.quote_lamports, expected.quote_lamports);
        assert_eq!(
            format!("{:?}", actual.movement),
            format!("{:?}", expected.movement)
        );
    }
}

#[test]
fn omitted_volume_does_not_relax_other_pump_or_malformed_encodings() {
    let (intent, _) = pump_fixture(PUMP_BUY_EXACT_QUOTE, 100, 1);
    let mut data = PUMP_BUY_EXACT_QUOTE.to_vec();
    data.extend_from_slice(&100_u64.to_le_bytes());
    data.extend_from_slice(&1_u64.to_le_bytes());
    for bad in [
        data[..23].to_vec(),
        [data.as_slice(), &[2]].concat(),
        [data.as_slice(), &[0, 0]].concat(),
    ] {
        assert!(SwapIntent::decode(pump::program_id(), intent.accounts.clone(), &bad).is_err());
    }
    data[..8].copy_from_slice(&PUMP_BUY);
    assert!(SwapIntent::decode(pump::program_id(), intent.accounts.clone(), &data).is_err());
    data[..8].copy_from_slice(&PUMP_SELL);
    data.push(0);
    assert!(SwapIntent::decode(pump::program_id(), intent.accounts.clone(), &data).is_err());
}

#[test]
fn impact_diagnostics_preserve_errors_and_identify_missing_or_invalid_state() {
    let (intent, accounts) = pump_fixture(PUMP_SELL, 100_000_000, 1);
    let expected = intent.predict(&accounts, 0, 256).unwrap();
    let detailed = intent.predict_detailed(&accounts, 0, 256).unwrap();
    assert_eq!(expected.quote_lamports, detailed.quote_lamports);
    for (index, stage) in [
        (0, ImpactStage::PumpPool),
        (1, ImpactStage::PumpGlobal),
        (2, ImpactStage::PumpMint),
        (3, ImpactStage::PumpBaseVault),
        (4, ImpactStage::PumpQuoteVault),
        (5, ImpactStage::PumpFeeConfig),
    ] {
        let mut missing = accounts.clone();
        missing.remove(index);
        let failure = intent.predict_detailed(&missing, 0, 256).unwrap_err();
        // Vault ownership is checked before amount extraction.
        let stage = if index == 3 || index == 4 {
            ImpactStage::PumpRelationships
        } else {
            stage
        };
        assert_eq!(failure.stage, stage);
        assert_eq!(failure.error, ImpactError::State);
        assert_eq!(intent.predict(&missing, 0, 256).unwrap_err(), failure.error);
    }
    let mut invalid = accounts;
    invalid[3].data[108] = 0;
    let failure = intent.predict_detailed(&invalid, 0, 256).unwrap_err();
    assert_eq!(failure.stage, ImpactStage::PumpBaseVault);
    assert_eq!(failure.error, ImpactError::State);
}

#[test]
fn nominal_amount_uses_local_price_without_full_fill_or_fee_quote() {
    use crate::large_trade::TargetIntent;
    use arb_contracts::TradeValuation;
    for (discriminator, basis) in [
        (PUMP_BUY_EXACT_QUOTE, TradeValuation::DeclaredWsolInput),
        (PUMP_SELL, TradeValuation::LocalTokenInput),
        (PUMP_BUY, TradeValuation::LocalTokenOutput),
    ] {
        let (intent, mut state) = pump_fixture(discriminator, 5_000_000_000, u64::MAX);
        state.push(mint(wsol()));
        let target = TargetIntent::from(intent);
        // Amount exceeds pool reserves. Nominal intent is known; complete fill is not claimed.
        let value = target.nominal(&state).unwrap();
        assert_eq!(value.quote_lamports, 5_000_000_000);
        assert_eq!(value.valuation, basis);
        assert!(target.dependencies().len() <= 5);
        state.retain(|a| a.owner != pump::program_id() || a.address == target.pool());
        assert!(
            target.nominal(&state).is_ok(),
            "no global fee config required for nominal valuation"
        );
        state
            .iter_mut()
            .find(|a| a.address == target.pool())
            .unwrap()
            .data[245..261]
            .copy_from_slice(&(-1_i128).to_le_bytes());
        assert!(
            target.nominal(&state).is_err(),
            "do not expand negative virtual-reserve pool support"
        );
    }
}
#[test]
fn nominal_dlmm_uses_one_active_bin_without_fill_walk_and_checks_extensions() {
    use crate::large_trade::TargetIntent;
    for swap_for_y in [false, true] {
        let (intent, mut state) = meteora_fixture(-1, swap_for_y);
        let p = intent.pool_intent().unwrap();
        state.push(vault(p.vaults[0], p.mints[0], p.pool, 1000));
        state.push(vault(p.vaults[1], p.mints[1], p.pool, 1000));
        let target = TargetIntent::from(intent);
        let extra = target.valuation_dependencies(&state).unwrap();
        assert_eq!(extra.len(), if swap_for_y { 6 } else { 5 });
        assert_eq!(target.nominal(&state).unwrap().quote_lamports, 50);
        state.retain(|a| a.owner != meteora::program_id() || a.address == p.pool);
        assert_eq!(target.nominal(&state).is_ok(), !swap_for_y);
    }
    assert_eq!(crate::large_trade::floor_value(3, 1, 2).unwrap(), 1);
    assert!(crate::large_trade::floor_value(u64::MAX, u128::MAX, 1).is_err());
    assert!(crate::large_trade::floor_value(1, 1, 0).is_err());
}

/// Generate an instruction-only, fee-free single-hop plan from the protocol fixture.
fn routed_fixture(
    direct: &SwapIntent,
    quoted: u64,
    slippage: u16,
    positive_fee: u16,
) -> crate::large_trade::TargetIntent {
    use crate::router;
    let p = direct.pool_intent().unwrap();
    let (mut keys, swap, extra) = if direct.program == pump::program_id() {
        let mut keys = vec![address(220); 31];
        for (to, from) in [
            (12, 0),
            (13, 1),
            (14, 2),
            (15, 3),
            (16, 4),
            (17, 5),
            (18, 6),
            (19, 7),
            (20, 8),
            (21, 11),
            (22, 12),
        ] {
            keys[to] = direct.accounts[from];
        }
        keys[11] = pump::program_id();
        keys[28] = pump::program_id();
        (keys, if p.input_index == 1 { 193 } else { 194 }, vec![0])
    } else {
        let mut keys = vec![address(220); 11];
        keys.extend_from_slice(&direct.accounts);
        keys[10] = meteora::program_id();
        let program_index = if direct.discriminator == METEORA_SWAP {
            14
        } else {
            15
        };
        keys[11 + program_index] = meteora::program_id();
        (
            keys,
            if direct.discriminator == METEORA_SWAP {
                38
            } else {
                75
            },
            if direct.discriminator == METEORA_SWAP {
                vec![]
            } else {
                vec![0; 4]
            },
        )
    };
    keys[0] = direct.accounts[if direct.program == pump::program_id() {
        1
    } else {
        10
    }];
    keys[1] = direct.accounts[if direct.program == pump::program_id() {
        5 + p.input_index
    } else {
        4
    }];
    keys[2] = direct.accounts[if direct.program == pump::program_id() {
        5 + 1 - p.input_index
    } else {
        5
    }];
    keys[3] = p.mints[p.input_index];
    keys[4] = p.mints[1 - p.input_index];
    keys[5] = p.programs[p.input_index];
    keys[6] = p.programs[1 - p.input_index];
    keys[8] = "D8cy77BBepLMngZx6ZukaTff5hCt1HrWyKk3Hnd9oitf"
        .parse()
        .unwrap();
    keys[9] = router::program_id();
    let mut data = router::ROUTE_V2.to_vec();
    data.extend(direct.amount.to_le_bytes());
    data.extend(quoted.to_le_bytes());
    data.extend(slippage.to_le_bytes());
    data.extend(0u16.to_le_bytes());
    data.extend(positive_fee.to_le_bytes());
    data.extend(1u32.to_le_bytes());
    data.push(swap);
    data.extend(extra);
    data.extend(10_000u16.to_le_bytes());
    data.extend([0, 1]);
    crate::large_trade::TargetIntent::Routed(Box::new(
        router::decode(router::program_id(), &keys, &data)
            .unwrap_or_else(|e| panic!("variant {swap}, fee {positive_fee}: {e:?}")),
    ))
}

#[test]
fn attributed_fee_free_single_hop_reuses_pump_and_dlmm_math_with_router_output_constraints() {
    for discriminator in [PUMP_BUY_EXACT_QUOTE, PUMP_SELL] {
        let (direct, state) = pump_fixture(discriminator, 100_000_000, 1);
        let expected = direct.predict(&state, 0, 256).unwrap();
        let routed = routed_fixture(&direct, 1, 0, 0);
        let actual = routed.predict_detailed(&state, 0, 256).unwrap();
        assert_eq!(actual.quote_lamports, expected.quote_lamports);
        assert_eq!(
            format!("{:?}", actual.movement),
            format!("{:?}", expected.movement)
        );
        assert!(routed
            .prediction_dependencies()
            .iter()
            .all(|k| state.iter().any(|a| a.address == *k)));
        assert_eq!(
            routed_fixture(&direct, u64::MAX, 0, 0)
                .predict_detailed(&state, 0, 256)
                .unwrap_err()
                .error,
            ImpactError::Arithmetic
        );
        // Recognized nominal route != proven impact when an output fee is unmodelled.
        assert_eq!(
            routed_fixture(&direct, 1, 0, 100)
                .predict_detailed(&state, 0, 256)
                .unwrap_err()
                .error,
            ImpactError::Unsupported
        );
    }
    for direction in [true, false] {
        let (direct, state) = meteora_fixture(0, direction);
        let expected = direct.predict(&state, 0, 256).unwrap();
        let actual = routed_fixture(&direct, 1, 0, 0)
            .predict_detailed(&state, 0, 256)
            .unwrap();
        assert_eq!(actual.quote_lamports, expected.quote_lamports);
        assert_eq!(
            format!("{:?}", actual.movement),
            format!("{:?}", expected.movement)
        );
    }
}

#[test]
fn impact_dependency_window_is_finite_and_not_a_trader_ata_or_full_market_subscription() {
    let (direct, state) = meteora_fixture(-1, true);
    let target = crate::large_trade::TargetIntent::from(direct);
    let keys = target.impact_dependencies(&state, 256).unwrap();
    assert!(keys.len() < 32);
    assert!(target.impact_dependencies(&state, 0).is_err());
    assert!(target.impact_dependencies(&state, 1025).is_err());
}

#[test]
fn dlmm_zero_bin_movement_is_a_known_result_but_inconsistent_reserves_are_not() {
    let (intent, mut state) = meteora_fixture(0, true);
    let quote = intent.predict(&state, 0, 256).unwrap();
    assert!(matches!(
        quote.movement,
        ImpactMovement::Meteora {
            start_bin: 0,
            end_bin: 0,
            ..
        }
    ));
    let reserve = intent.accounts[3];
    let output = state.iter_mut().find(|a| a.address == reserve).unwrap();
    output.data[64..72].copy_from_slice(&0u64.to_le_bytes());
    assert_eq!(
        intent.predict(&state, 0, 256).unwrap_err(),
        ImpactError::Coverage
    );
    state
        .iter_mut()
        .find(|a| a.address == reserve)
        .unwrap()
        .owner = pump::program_id();
    assert_eq!(
        intent.predict(&state, 0, 256).unwrap_err(),
        ImpactError::State
    );
}
