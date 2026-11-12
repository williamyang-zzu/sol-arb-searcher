use super::*;
use arb_protocol_adapters::AccountSnapshot;
fn a(b: u8) -> Address {
    Address::new([b; 32])
}
fn account(b: u8, slot: u64, sequence: u64) -> AccountSnapshot {
    AccountSnapshot {
        address: a(b),
        owner: a(200),
        slot,
        local_sequence: sequence,
        data: vec![b],
    }
}
fn ready_cache() -> Cache {
    let mut c = Cache::default();
    c.replace_plan(Plan {
        generation: 1,
        accounts: BTreeSet::from([a(1), a(2)]),
    });
    c.completed(1, 10, Instant::now());
    c.baseline(&BTreeSet::from([a(1), a(2)]), 11, vec![account(1, 11, 0)])
        .unwrap();
    c.completed(1, 11, Instant::now());
    c
}
fn view(c: &Cache, slot: u64) -> Option<LocalView> {
    c.view(
        &BTreeSet::from([a(1), a(2)]),
        slot,
        32,
        Duration::from_secs(5),
        Instant::now(),
    )
}
#[test]
fn sent_filter_is_not_installation_or_readiness() {
    let mut c = Cache::default();
    c.replace_plan(Plan {
        generation: 1,
        accounts: BTreeSet::from([a(1)]),
    });
    assert!(c.installation_floor(&BTreeSet::from([a(1)])).is_none());
    assert!(c
        .baseline(&BTreeSet::from([a(1)]), 11, vec![account(1, 11, 0)])
        .is_err());
    c.completed(0, 12, Instant::now());
    assert!(c.installation_floor(&BTreeSet::from([a(1)])).is_none());
}
#[test]
fn unchanged_accounts_advance_by_fifo_fence_not_fake_write_slots() {
    let mut c = ready_cache();
    c.completed(1, 15, Instant::now());
    c.compact();
    let v = view(&c, 15).unwrap();
    assert_eq!(v.context_slot, 15);
    assert_eq!(v.accounts[&a(1)].as_ref().unwrap().slot, 11);
    assert!(v.accounts[&a(2)].is_none());
    assert!(v
        .accounts(&[a(3)], None)
        .unwrap_err()
        .downcast_ref::<MissingDependencies>()
        .is_some());
}
#[test]
fn future_writes_wait_for_fifo_and_same_slot_versions_are_ordered() {
    let mut c = ready_cache();
    c.write(account(1, 12, 3), false).unwrap();
    c.write(account(1, 12, 2), false).unwrap();
    assert_eq!(
        view(&c, 11).unwrap().accounts[&a(1)]
            .as_ref()
            .unwrap()
            .local_sequence,
        0
    );
    assert!(view(&c, 12).is_none());
    c.completed(1, 12, Instant::now());
    assert_eq!(
        view(&c, 12).unwrap().accounts[&a(1)]
            .as_ref()
            .unwrap()
            .local_sequence,
        3
    );
}
#[test]
fn retained_members_survive_changes_added_members_require_new_baseline() {
    let mut c = ready_cache();
    c.replace_plan(Plan {
        generation: 2,
        accounts: BTreeSet::from([a(1), a(2), a(3)]),
    });
    assert!(view(&c, 11).is_some());
    assert!(c.installation_floor(&BTreeSet::from([a(3)])).is_none());
    c.completed(1, 12, Instant::now());
    assert!(c.installation_floor(&BTreeSet::from([a(3)])).is_none());
    c.completed(2, 13, Instant::now());
    assert_eq!(c.installation_floor(&BTreeSet::from([a(3)])), Some(13));
    assert!(c
        .view(
            &BTreeSet::from([a(3)]),
            13,
            32,
            Duration::from_secs(5),
            Instant::now()
        )
        .is_none());
}
#[test]
fn retained_installed_keys_can_load_baseline_while_new_generation_is_pending() {
    let mut c = Cache::default();
    let retained = BTreeSet::from([a(1)]);
    c.replace_plan(Plan {
        generation: 1,
        accounts: retained.clone(),
    });
    c.completed(1, 10, Instant::now());
    c.replace_plan(Plan {
        generation: 2,
        accounts: BTreeSet::from([a(1), a(2)]),
    });
    assert_eq!(c.installation_floor(&retained), Some(10));
    assert!(c.installation_floor(&BTreeSet::from([a(2)])).is_none());
    c.baseline(&retained, 11, vec![account(1, 11, 0)]).unwrap();
    c.completed(1, 11, Instant::now());
    assert!(c
        .view(&retained, 11, 32, Duration::from_secs(5), Instant::now())
        .is_some());
    assert!(c
        .view(
            &BTreeSet::from([a(2)]),
            11,
            32,
            Duration::from_secs(5),
            Instant::now()
        )
        .is_none());
}

#[test]
fn reconnect_and_stale_progress_revoke_views() {
    let mut c = ready_cache();
    let epoch_view = view(&c, 11).unwrap();
    c.reset();
    assert!(view(&c, 11).is_none());
    assert_eq!(epoch_view.context_slot, 11);
    let c = ready_cache();
    assert!(c
        .view(
            &BTreeSet::from([a(1)]),
            11,
            32,
            Duration::from_secs(5),
            Instant::now() + Duration::from_secs(6)
        )
        .is_none());
}
#[test]
fn late_write_after_compaction_requires_repair() {
    let mut c = ready_cache();
    c.completed(1, 13, Instant::now());
    c.compact();
    assert!(c.write(account(1, 12, 1), false).is_err());
}
#[test]
fn deletion_is_known_absence_and_readdition_requires_baseline() {
    let mut c = ready_cache();
    c.write(account(1, 12, 1), true).unwrap();
    c.completed(1, 12, Instant::now());
    assert!(view(&c, 12).unwrap().accounts[&a(1)].is_none());
    c.replace_plan(Plan {
        generation: 2,
        accounts: BTreeSet::from([a(2)]),
    });
    c.completed(2, 13, Instant::now());
    c.replace_plan(Plan {
        generation: 3,
        accounts: BTreeSet::from([a(1), a(2)]),
    });
    c.completed(3, 14, Instant::now());
    assert!(view(&c, 14).is_none());
}
#[test]
fn version_pressure_and_conflicts_are_not_silent_drops() {
    let mut c = ready_cache();
    c.write(account(1, 12, 1), false).unwrap();
    let mut conflict = account(1, 12, 1);
    conflict.data = vec![9];
    assert!(c.write(conflict, false).is_err());
    for n in 2..=4096 {
        c.write(account(1, 12, n), false).unwrap();
    }
    assert!(c.write(account(1, 12, 4097), false).is_err());
    let mut slots = ready_cache();
    for slot in 12..140 {
        slots.write(account(1, slot, 1), false).unwrap();
    }
    assert_eq!(
        slots.write(account(1, 140, 1), false),
        Err(WriteFailure::VersionCapacity)
    );
}

#[test]
fn same_slot_coalescing_keeps_final_payload_and_detects_older_conflicts() {
    let mut c = ready_cache();
    c.history.capacity = 32;
    c.seal_history();
    for n in (1..=1000).rev() {
        let mut update = account(1, 12, n);
        update.data = n.to_le_bytes().to_vec();
        c.write(update, false).unwrap();
    }
    assert_eq!(c.same_slot_coalesced, 999);
    assert_eq!(c.cold_write_repairs, 0);
    let mut replay = account(1, 12, 1);
    replay.data = 1_u64.to_le_bytes().to_vec();
    c.write(replay.clone(), false).unwrap();
    replay.data = vec![9];
    assert_eq!(
        c.write(replay, false),
        Err(WriteFailure::ConflictingVersion)
    );
    c.completed(1, 12, Instant::now());
    c.seal_history();
    let now = Instant::now();
    let keys = BTreeSet::from([a(1)]);
    let prior = c
        .historical(None, 12, now, Duration::from_secs(1), 32, &keys)
        .unwrap();
    assert_eq!(
        prior.project(&keys).unwrap().accounts[&a(1)]
            .as_ref()
            .unwrap()
            .slot,
        11
    );
    assert_eq!(
        view(&c, 12).unwrap().accounts[&a(1)]
            .as_ref()
            .unwrap()
            .local_sequence,
        1000
    );
    c.compact();
    // Fingerprint storage is charged and released with the consumed slot.
    assert_eq!(c.bytes(), c.history.bytes() + 8);
}

#[test]
fn cold_pressure_requires_a_covering_baseline_and_preserves_other_ready_keys() {
    let mut c = ready_cache();
    let cold = BTreeSet::from([a(3)]);
    let hot = BTreeSet::from([a(1), a(2)]);
    c.replace_plan(Plan {
        generation: 2,
        accounts: BTreeSet::from([a(1), a(2), a(3)]),
    });
    c.completed(2, 12, Instant::now());
    for slot in 200..328 {
        c.write(account(3, slot, 1), false).unwrap();
    }
    // The arriving slot is older than discarded future writes: floor must be327.
    c.write(account(3, 199, 1), false).unwrap();
    assert_eq!(c.cold_write_repairs, 1);
    assert_eq!(c.installation_floor(&cold), Some(327));
    assert!(c.needs_baseline(&cold));
    assert!(c
        .view(&hot, 12, 32, Duration::from_secs(1), Instant::now())
        .is_some());
    assert!(c
        .view(&cold, 12, 32, Duration::from_secs(1), Instant::now())
        .is_none());
    assert!(c.baseline(&cold, 326, vec![account(3, 326, 0)]).is_err());
    c.write(account(3, 327, 2), false).unwrap(); // Covered by required future baseline, not READY.
    assert!(c.needs_baseline(&cold));
    c.baseline(&cold, 327, vec![account(3, 327, 0)]).unwrap();
    assert!(c
        .view(&cold, 12, 32, Duration::from_secs(1), Instant::now())
        .is_none());
    c.completed(2, 327, Instant::now());
    assert!(c
        .view(&cold, 327, 32, Duration::from_secs(1), Instant::now())
        .is_some());
}

#[test]
fn cold_byte_pressure_repairs_only_unknown_keys_and_raises_the_rpc_floor() {
    let mut c = ready_cache();
    c.replace_plan(Plan {
        generation: 2,
        accounts: BTreeSet::from([a(1), a(2), a(3)]),
    });
    c.completed(2, 12, Instant::now());
    c.write(account(3, 13, 1), false).unwrap();
    assert!(c.bytes() > 1);
    c.trim_history(1);
    assert_eq!(c.bytes(), 1);
    assert_eq!(c.cold_write_repairs, 1);
    assert_eq!(c.installation_floor(&BTreeSet::from([a(3)])), Some(13));
    assert!(view(&c, 12).is_some());
    assert!(c
        .baseline(&BTreeSet::from([a(3)]), 12, vec![account(3, 12, 0)])
        .is_err());
}

#[test]
fn cold_fingerprint_exhaustion_cannot_retroactively_authorize_the_original_event() {
    let mut c = ready_cache();
    c.history.capacity = 32;
    let keys = BTreeSet::from([a(3)]);
    c.replace_plan(Plan {
        generation: 2,
        accounts: BTreeSet::from([a(1), a(2), a(3)]),
    });
    c.completed(2, 12, Instant::now());
    let received = Instant::now();
    for version in 1..=5000 {
        c.write(account(3, 13, version), false).unwrap();
    }
    assert_eq!(c.cold_write_repairs, 1);
    assert_eq!(c.installation_floor(&keys), Some(13));
    assert!(c.needs_baseline(&keys));
    c.baseline(&keys, 13, vec![account(3, 13, 0)]).unwrap();
    c.completed(2, 13, Instant::now());
    c.seal_history();
    assert!(c
        .historical(None, 14, received, Duration::from_secs(1), 32, &keys)
        .is_none());
    assert!(c
        .historical(None, 14, Instant::now(), Duration::from_secs(1), 32, &keys)
        .is_some());
}
#[test]
fn baseline_keeps_writes_newer_than_confirmed_bank() {
    let mut c = ready_cache();
    c.write(account(1, 13, 4), false).unwrap();
    c.baseline(&BTreeSet::from([a(1), a(2)]), 12, vec![account(1, 12, 0)])
        .unwrap();
    c.completed(1, 13, Instant::now());
    assert_eq!(
        view(&c, 13).unwrap().accounts[&a(1)]
            .as_ref()
            .unwrap()
            .local_sequence,
        4
    );
}
fn handle() -> PrewarmHandle {
    let (_, health) = watch::channel(Some(1));
    let mut state = State {
        connected_epoch: Some(1),
        ..Default::default()
    };
    state.cache.progress_at = Some(Instant::now());
    PrewarmHandle {
        state: Arc::new(RwLock::new(state)),
        transport_healthy: health,
        config: PrewarmConfig::default(),
        max_lag: 32,
        max_age: Duration::from_secs(5),
    }
}

#[test]
fn wallet_directory_precedes_route_ready_and_unknown_metadata_keeps_membership() {
    use arb_protocol_adapters::pump;
    let (h, req) = prepared_family();
    {
        let mut s = h.state.write().unwrap();
        s.recipes.get_mut(&req.scope).unwrap().ready_since = None;
        let token = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
            .parse()
            .unwrap();
        let mut mint = account(1, 12, 1);
        mint.owner = token;
        let mut pool = account(2, 12, 1);
        pool.owner = pump::program_id();
        pool.data = vec![0; pump::POOL_PREFIX_LEN];
        pool.data[..8].copy_from_slice(&pump::POOL_DISCRIMINATOR);
        pool.data[43..75].copy_from_slice(&a(1).to_bytes());
        pool.data[75..107].copy_from_slice(&crate::universe::wsol_address().to_bytes());
        pool.data[244] = 1;
        s.cache.write(mint, false).unwrap();
        s.cache.write(pool, false).unwrap();
        s.cache.completed(1, 12, Instant::now());
    }
    let (ids, mints, hints) = h.account_preparation_hints().unwrap();
    assert_eq!(ids.len(), 1);
    assert_eq!(mints, vec![a(1)]);
    assert_eq!(hints.len(), 1);
    assert!(hints[0].needs_cashback);
    assert!(h.state.read().unwrap().recipes[&req.scope]
        .ready_since
        .is_none());
    h.state
        .write()
        .unwrap()
        .cache
        .write(account(1, 13, 1), false)
        .unwrap();
    h.state
        .write()
        .unwrap()
        .cache
        .completed(1, 13, Instant::now());
    let (_, mints, hints) = h.account_preparation_hints().unwrap();
    assert_eq!(mints, vec![a(1)]);
    assert!(hints.is_empty());
    h.state.write().unwrap().connected_epoch = None;
    assert!(h.account_preparation_hints().is_none());
}
fn request() -> MaterializationRequest {
    MaterializationRequest {
        scope: MaterializationScope::PumpAnchored {
            target_mint: a(1),
            pump_pool: a(2),
        },
        meteora_pairs: vec![],
        min_context_slot: 11,
    }
}
#[test]
fn new_pool_first_event_is_not_retroactively_admitted() {
    let h = handle();
    let req = request();
    let received = Instant::now();
    h.hint(req.clone(), false);
    assert!(!h.event_allowed(req.scope, a(2), 20, received));
    h.state
        .write()
        .unwrap()
        .matured_pools
        .insert(a(2), (Instant::now(), 20));
    assert!(!h.event_allowed(req.scope, a(2), 20, received));
    let later = Instant::now() + Duration::from_secs(1);
    assert!(!h.event_allowed(req.scope, a(2), 20, later));
    assert!(h.event_allowed(req.scope, a(2), 21, later));
    h.state.write().unwrap().reset(RepairReason::AuthorityGap);
    // A prior independently warmed pool may use ordinary fallback during cache repair.
    assert!(h.event_allowed(req.scope, a(2), 22, later));
    assert!(!h.event_allowed(req.scope, a(3), 22, later));
}
#[test]
fn old_directory_pools_keep_bounded_rpc_fallback_and_pins_are_released() {
    let mut h = handle();
    h.config.max_routes = 1;
    h.state.write().unwrap().baseline_pools = Some(BTreeSet::from([a(2)]));
    let req = request();
    assert!(h.event_allowed(req.scope, a(2), 20, Instant::now()));
    h.hint(req.clone(), true);
    let mut next = req.clone();
    next.scope = MaterializationScope::PumpAnchored {
        target_mint: a(3),
        pump_pool: a(4),
    };
    h.hint(next.clone(), false);
    assert!(h.state.read().unwrap().recipes.contains_key(&req.scope));
    h.set_pins(&BTreeSet::new());
    h.state
        .write()
        .unwrap()
        .recipes
        .get_mut(&req.scope)
        .unwrap()
        .admitted = Instant::now().checked_sub(MIN_ROUTE_RESIDENCE).unwrap();
    h.hint(next.clone(), false);
    assert!(h.state.read().unwrap().recipes.contains_key(&req.scope));
    h.state
        .write()
        .unwrap()
        .recipes
        .get_mut(&req.scope)
        .unwrap()
        .recent_until = None;
    h.hint(next.clone(), false);
    assert!(h.state.read().unwrap().recipes.contains_key(&next.scope));
}
#[test]
fn ordinary_hints_cannot_evict_a_just_admitted_preparing_route() {
    let mut h = handle();
    h.config.max_routes = 1;
    let req = request();
    h.hint(req.clone(), false);
    let mut next = req.clone();
    next.scope = MaterializationScope::PumpAnchored {
        target_mint: a(3),
        pump_pool: a(4),
    };
    for _ in 0..30 {
        h.hint(next.clone(), false);
    }
    assert!(h.state.read().unwrap().recipes.contains_key(&req.scope));
    assert!(!h.state.read().unwrap().recipes.contains_key(&next.scope));
    assert_eq!(h.counters().admission_deferred, 30);
    h.hint(next.clone(), true); // pending/active work outranks the ordinary preparation lease
    assert!(h.state.read().unwrap().recipes.contains_key(&next.scope));
    assert!(!h.state.read().unwrap().recipes.contains_key(&req.scope));
}

#[test]
fn repair_counters_keep_distinct_causes_and_revoke_views() {
    let h = handle();
    let mut s = h.state.write().unwrap();
    for reason in [
        RepairReason::Connection,
        RepairReason::TransportGap,
        RepairReason::AuthorityGap,
        RepairReason::LateWrite,
        RepairReason::ConflictingWrite,
        RepairReason::Versions,
        RepairReason::Bytes,
    ] {
        s.cache = ready_cache();
        s.reset(reason);
        assert!(view(&s.cache, 11).is_none());
    }
    let c = s.counters;
    assert_eq!(c.state_repairs, 7);
    assert_eq!(
        [
            c.repair_connection,
            c.repair_transport_gap,
            c.repair_authority_gap,
            c.repair_late_write,
            c.repair_conflicting_write,
            c.repair_versions,
            c.repair_bytes
        ],
        [1; 7]
    );
}
#[test]
fn empty_plan_does_not_subscribe_all_accounts_and_has_full_payloads() {
    let p = Plan::default().request();
    assert!(p.accounts.is_empty());
    assert!(p.accounts_data_slice.is_empty());
    assert_eq!(p.slots.len(), 1);
    let p = Plan {
        generation: 2,
        accounts: BTreeSet::from([a(1)]),
    }
    .request();
    assert_eq!(p.accounts["prewarm-2"].account.len(), 1);
}

#[test]
fn new_connection_watch_cannot_authorize_old_consumer_epoch() {
    let mut h = handle();
    let (health, rx) = watch::channel(Some(1));
    h.transport_healthy = rx;
    h.state.write().unwrap().cache = ready_cache();
    assert!(h.valid_epoch(0));
    health.send_replace(Some(2)); // new stream is live before Connected reaches account FIFO
    assert!(!h.valid_epoch(0));
    assert!(h.view(&request()).is_none());
    health.send_replace(Some(1));
    assert!(h.valid_epoch(0));
    h.invalidate_authority();
    assert!(!h.valid_epoch(0));
}

#[test]
fn local_view_must_also_be_near_the_independent_main_head() {
    let h = handle();
    h.hint(request(), false);
    h.state.write().unwrap().cache = ready_cache();
    h.state
        .write()
        .unwrap()
        .recipes
        .get_mut(&request().scope)
        .unwrap()
        .ready_since = Some((Instant::now(), 11));
    h.state
        .write()
        .unwrap()
        .recipes
        .get_mut(&request().scope)
        .unwrap()
        .account_admitted_at = Some(Instant::now());
    assert!(h.view_at(&request(), 12).is_some());
    assert!(h.view_at(&request(), 50).is_none());
    assert_eq!(h.counters().miss_coverage, 1);
}

#[test]
fn configuration_cannot_remove_resource_bounds() {
    let mut c = PrewarmConfig::default();
    assert!(c.validate().is_ok());
    c.max_routes = 0;
    assert!(c.validate().is_err());
    c.max_routes = 1;
    c.max_accounts = usize::MAX;
    assert!(c.validate().is_err());
    c.max_accounts = 512;
    c.rpc_interval = Duration::ZERO;
    assert!(c.validate().is_err());
}

fn prepared_family() -> (PrewarmHandle, MaterializationRequest) {
    let h = handle();
    let mut req = request();
    req.meteora_pairs = vec![materializer::PairMaterializationRef {
        address: a(3),
        swap_count_1m: 0,
    }];
    h.hint(req.clone(), false);
    {
        let mut s = h.state.write().unwrap();
        let keys = initial_keys(&req);
        s.cache.replace_plan(Plan {
            generation: 1,
            accounts: keys.clone(),
        });
        s.cache.completed(1, 10, Instant::now());
        s.cache
            .baseline(
                &keys,
                11,
                vec![account(1, 11, 0), account(2, 11, 0), account(3, 11, 0)],
            )
            .unwrap();
        s.cache.completed(1, 11, Instant::now());
        s.recipes.get_mut(&req.scope).unwrap().ready_since = Some((Instant::now(), 11));
        s.recipes.get_mut(&req.scope).unwrap().account_admitted_at = Some(Instant::now());
    }
    (h, req)
}
#[test]
fn initial_keys_are_not_a_ready_execution_cohort() {
    let (h, req) = prepared_family();
    h.state
        .write()
        .unwrap()
        .recipes
        .get_mut(&req.scope)
        .unwrap()
        .ready_since = None;
    assert!(h.view(&req).is_none());
    assert_eq!(h.counters().miss_dependencies, 1);
}
#[test]
fn activity_metadata_preserves_dependencies_but_membership_changes_revoke_readiness() {
    let (h, mut req) = prepared_family();
    req.meteora_pairs[0].swap_count_1m = 7;
    h.hint(req.clone(), false);
    assert!(h.view(&req).is_some());
    assert_eq!(
        h.state.read().unwrap().recipes[&req.scope]
            .request
            .meteora_pairs[0]
            .swap_count_1m,
        7
    );
    req.meteora_pairs
        .push(materializer::PairMaterializationRef {
            address: a(4),
            swap_count_1m: 0,
        });
    h.hint(req.clone(), false);
    assert!(h.view(&req).is_none());
}
#[test]
fn exact_events_reuse_certified_same_family_without_reselecting_a_pool() {
    let (h, mut req) = prepared_family();
    req.scope = MaterializationScope::Exact(arb_contracts::CandidateKey {
        target_mint: a(1),
        pump_pool: a(2),
        meteora_pool: a(3),
    });
    assert!(h.view(&req).is_some());
    assert_eq!(h.counters().shared_views, 1);
    req.meteora_pairs[0].address = a(4);
    assert!(h.view(&req).is_none());
}
#[tokio::test]
async fn warm_cohort_waits_for_event_fence_without_counting_each_poll_as_a_miss() {
    let (h, mut req) = prepared_family();
    req.min_context_slot = 12;
    let update = h.clone();
    let writer = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(40)).await;
        update
            .state
            .write()
            .unwrap()
            .cache
            .completed(1, 12, Instant::now());
    });
    let (_, v) = h
        .view_after_catchup(&req, 12, Duration::from_millis(200))
        .await
        .unwrap();
    assert_eq!(v.context_slot, 12);
    writer.await.unwrap();
    assert_eq!(h.counters().catchup_waits, 1);
    assert_eq!(h.counters().catchup_ready, 1);
    assert_eq!(h.counters().local_misses, 0);
    assert_eq!(h.counters().rpc_fallbacks, 0);
}
#[tokio::test]
async fn catchup_timeout_and_authority_loss_remain_closed_and_bounded() {
    let (h, mut req) = prepared_family();
    req.min_context_slot = 12;
    assert!(h
        .view_after_catchup(&req, 12, Duration::from_millis(30))
        .await
        .is_none());
    assert_eq!(h.counters().catchup_timeout, 1);
    let reset = h.clone();
    let invalidator = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(10)).await;
        reset.invalidate_authority();
    });
    assert!(h
        .view_after_catchup(&req, 12, Duration::from_millis(200))
        .await
        .is_none());
    invalidator.await.unwrap();
    assert_eq!(h.counters().miss_transport, 1);
}

fn unique_key(n: u32) -> Address {
    let mut bytes = [0; 32];
    bytes[..4].copy_from_slice(&n.to_le_bytes());
    Address::new(bytes)
}
fn budget_scope(
    h: &PrewarmHandle,
    n: u8,
    keys: BTreeSet<Address>,
    pinned: bool,
) -> MaterializationScope {
    let mut req = request();
    req.scope = MaterializationScope::PumpAnchored {
        target_mint: a(n),
        pump_pool: a(n.wrapping_add(100)),
    };
    let scope = req.scope;
    h.hint(req, pinned);
    h.state
        .write()
        .unwrap()
        .recipes
        .get_mut(&scope)
        .unwrap()
        .required = keys;
    scope
}
#[test]
fn ready_idle_is_optional_and_recovery_deadline_does_not_follow_activity() {
    let (mut h, req) = prepared_family();
    let now = Instant::now();
    h.state
        .write()
        .unwrap()
        .recipes
        .get_mut(&req.scope)
        .unwrap()
        .touched = now.checked_sub(Duration::from_secs(3600)).unwrap();
    retention::expire(&mut h.state.write().unwrap(), &h.config, now);
    assert!(h.state.read().unwrap().recipes.contains_key(&req.scope));
    h.state
        .write()
        .unwrap()
        .recipes
        .get_mut(&req.scope)
        .unwrap()
        .invalidate(now);
    retention::expire(&mut h.state.write().unwrap(), &h.config, now);
    assert!(h.state.read().unwrap().recipes.contains_key(&req.scope));
    h.hint(req.clone(), false);
    h.state
        .write()
        .unwrap()
        .recipes
        .get_mut(&req.scope)
        .unwrap()
        .invalidate(now + Duration::from_secs(60));
    assert_eq!(
        h.state.read().unwrap().recipes[&req.scope].unready_since,
        Some(now)
    );
    retention::expire(
        &mut h.state.write().unwrap(),
        &h.config,
        now + Duration::from_secs(121),
    );
    assert!(!h.state.read().unwrap().recipes.contains_key(&req.scope));
    assert_eq!(h.counters().unready_expired, 1);
    let (h2, req2) = prepared_family();
    h.config.ready_idle_ttl = Some(Duration::from_secs(120));
    h2.state
        .write()
        .unwrap()
        .recipes
        .get_mut(&req2.scope)
        .unwrap()
        .touched = now.checked_sub(Duration::from_secs(3600)).unwrap();
    retention::expire(&mut h2.state.write().unwrap(), &h.config, now);
    assert_eq!(h2.counters().ready_idle_expired, 1);
}
#[test]
fn sixty_four_scopes_share_accounts_and_expire_only_when_unready_and_unpinned() {
    let h = handle();
    let now = Instant::now();
    for n in 1..=64 {
        budget_scope(
            &h,
            n,
            BTreeSet::from([
                unique_key(1000),
                unique_key(1001),
                unique_key(2000 + u32::from(n)),
            ]),
            false,
        );
    }
    let keys = retention::allocate(&mut h.state.write().unwrap(), &h.config, now);
    assert_eq!(keys.len(), 66);
    assert_eq!(h.state.read().unwrap().recipes.len(), 64);
    assert!(h
        .state
        .read()
        .unwrap()
        .recipes
        .values()
        .all(|r| r.account_admitted_at.is_some()));
    let scope = *h.state.read().unwrap().recipes.keys().next().unwrap();
    h.state
        .write()
        .unwrap()
        .recipes
        .get_mut(&scope)
        .unwrap()
        .pinned = true;
    retention::expire(
        &mut h.state.write().unwrap(),
        &h.config,
        now + Duration::from_secs(121),
    );
    assert_eq!(h.state.read().unwrap().recipes.len(), 1);
    assert_eq!(h.counters().unready_expired, 63);
}
#[test]
fn overbudget_scope_does_not_block_other_admissions_or_displace_existing_pins() {
    let h = handle();
    let now = Instant::now();
    let mut existing = Vec::new();
    for n in 1..=5 {
        existing.push(budget_scope(
            &h,
            n,
            (0..100)
                .map(|i| unique_key(1000 + u32::from(n) * 100 + i))
                .collect(),
            true,
        ));
    }
    assert_eq!(
        retention::allocate(&mut h.state.write().unwrap(), &h.config, now).len(),
        500
    );
    let big = budget_scope(
        &h,
        6,
        (0..100).map(|i| unique_key(3000 + i)).collect(),
        true,
    );
    let small = budget_scope(
        &h,
        7,
        (0..12).map(|i| unique_key(4000 + i)).collect(),
        false,
    );
    let keys = retention::allocate(&mut h.state.write().unwrap(), &h.config, now);
    assert_eq!(keys.len(), 512);
    let s = h.state.read().unwrap();
    assert!(existing
        .iter()
        .all(|key| s.recipes[key].account_admitted_at.is_some()));
    assert!(s.recipes[&big].account_admitted_at.is_none());
    assert!(s.recipes[&small].account_admitted_at.is_some());
    drop(s);
    assert_eq!(h.counters().account_deferred, 1);
    retention::allocate(&mut h.state.write().unwrap(), &h.config, now);
    assert_eq!(h.counters().account_deferred, 1); // blocked transitions, not every maintenance tick
}
#[test]
fn dependency_growth_replans_within_budget_and_revokes_deferred_views() {
    let mut h = handle();
    h.config.max_accounts = 195;
    let now = Instant::now();
    let first = budget_scope(&h, 1, (0..95).map(|n| unique_key(1000 + n)).collect(), true);
    let second = budget_scope(
        &h,
        2,
        (0..100).map(|n| unique_key(2000 + n)).collect(),
        false,
    );
    let (plans, _) = watch::channel(Plan::default());
    h.state.write().unwrap().cache.completed(0, 10, now);
    maintain(&h, &plans);
    assert_eq!(plans.borrow().accounts.len(), 195);
    {
        let mut s = h.state.write().unwrap();
        s.cache.completed(1, 11, now);
        let r = s.recipes.get_mut(&first).unwrap();
        r.required.extend((95..100).map(|n| unique_key(1000 + n)));
        r.invalidate(now);
        s.recipes.get_mut(&second).unwrap().ready_since = Some((now, 11));
    }
    maintain(&h, &plans);
    assert_eq!(plans.borrow().generation, 2);
    assert_eq!(plans.borrow().accounts.len(), 100);
    assert!(h.state.read().unwrap().recipes[&second]
        .ready_since
        .is_none());
    assert_eq!(h.counters().account_evictions, 1);
}
#[test]
fn future_baseline_waits_for_stream_without_repeated_rpc_baselines() {
    let mut c = ready_cache();
    let keys = BTreeSet::from([a(1), a(2)]);
    c.baseline(&keys, 20, vec![account(1, 20, 0)]).unwrap();
    assert!(view(&c, 11).is_none());
    assert!(!c.needs_baseline(&keys));
    assert!(c.needs_baseline(&BTreeSet::from([a(3)])));
    c.completed(1, 20, Instant::now());
    assert!(view(&c, 20).is_some());
    c.reset();
    assert!(c.needs_baseline(&keys));
}

#[test]
fn unrelated_sibling_scope_does_not_overfill_an_already_complete_event_view() {
    let (h, req) = prepared_family();
    let now = Instant::now();
    let mut sibling = req.clone();
    sibling.scope = MaterializationScope::Exact(arb_contracts::CandidateKey {
        target_mint: req.scope.target_mint(),
        pump_pool: req.scope.pump_pool(),
        meteora_pool: a(4),
    });
    sibling.meteora_pairs[0].address = a(4);
    h.hint(sibling.clone(), false);
    let sibling_keys = (0..100)
        .map(|n| unique_key(10000 + n))
        .collect::<BTreeSet<_>>();
    {
        let mut s = h.state.write().unwrap();
        let mut all = initial_keys(&req);
        all.extend(&sibling_keys);
        s.cache.replace_plan(Plan {
            generation: 2,
            accounts: all,
        });
        s.cache.completed(2, 12, now);
        s.cache.baseline(&sibling_keys, 12, vec![]).unwrap();
        let r = s.recipes.get_mut(&sibling.scope).unwrap();
        r.required = sibling_keys;
        r.account_admitted_at = Some(now);
        r.ready_since = Some((now, 12));
    }
    assert!(h.view(&req).is_some());
}

#[test]
fn cold_preparation_residence_cannot_displace_an_established_account_cohort() {
    let mut h = handle();
    h.config.max_accounts = 100;
    let now = Instant::now();
    let old = now.checked_sub(Duration::from_secs(60)).unwrap();
    let established = budget_scope(&h, 1, (0..100).map(unique_key).collect(), false);
    {
        let mut s = h.state.write().unwrap();
        let r = s.recipes.get_mut(&established).unwrap();
        r.account_admitted_at = Some(old);
        r.ready_since = Some((old, 11));
        r.touched = old;
    }
    let cold = budget_scope(&h, 2, (100..200).map(unique_key).collect(), false);
    {
        let mut s = h.state.write().unwrap();
        s.recipes.get_mut(&cold).unwrap().account_admitted_at = Some(now);
    }
    retention::allocate(&mut h.state.write().unwrap(), &h.config, now);
    let s = h.state.read().unwrap();
    assert!(s.recipes[&established].account_admitted_at.is_some());
    assert!(s.recipes[&established].ready_since.is_some());
    assert!(s.recipes[&cold].account_admitted_at.is_none());
}

#[test]
fn ordinary_scope_pressure_releases_unfinished_work_before_ready_scope() {
    let mut h = handle();
    h.config.max_routes = 2;
    let now = Instant::now();
    let old = now.checked_sub(Duration::from_secs(60)).unwrap();
    let ready = budget_scope(&h, 1, BTreeSet::from([unique_key(1)]), false);
    let unfinished = budget_scope(&h, 2, BTreeSet::from([unique_key(2)]), false);
    {
        let mut s = h.state.write().unwrap();
        for r in s.recipes.values_mut() {
            r.admitted = old;
            r.touched = old;
        }
        s.recipes.get_mut(&ready).unwrap().ready_since = Some((old, 11));
        s.recipes.get_mut(&unfinished).unwrap().touched = old + Duration::from_secs(1);
    }
    budget_scope(&h, 3, BTreeSet::from([unique_key(3)]), false);
    let s = h.state.read().unwrap();
    assert!(s.recipes.contains_key(&ready));
    assert!(!s.recipes.contains_key(&unfinished));
}

#[test]
fn recovering_established_cohort_keeps_residence_but_yields_to_a_current_pin() {
    let mut h = handle();
    h.config.max_accounts = 100;
    let now = Instant::now();
    let established = budget_scope(&h, 1, (0..100).map(unique_key).collect(), false);
    {
        let mut s = h.state.write().unwrap();
        let r = s.recipes.get_mut(&established).unwrap();
        r.account_admitted_at = Some(now.checked_sub(Duration::from_secs(60)).unwrap());
        r.prepared_once = true;
        r.unready_since = Some(now);
        r.touched = now.checked_sub(Duration::from_secs(60)).unwrap();
    }
    let cold = budget_scope(&h, 2, (100..200).map(unique_key).collect(), false);
    retention::allocate(&mut h.state.write().unwrap(), &h.config, now);
    assert!(h.state.read().unwrap().recipes[&established]
        .account_admitted_at
        .is_some());
    h.state
        .write()
        .unwrap()
        .recipes
        .get_mut(&cold)
        .unwrap()
        .pinned = true;
    retention::allocate(&mut h.state.write().unwrap(), &h.config, now);
    assert!(h.state.read().unwrap().recipes[&cold]
        .account_admitted_at
        .is_some());
    assert!(h.state.read().unwrap().recipes[&established]
        .account_admitted_at
        .is_none());
    retention::expire(
        &mut h.state.write().unwrap(),
        &h.config,
        now + Duration::from_secs(121),
    );
    assert!(!h.state.read().unwrap().recipes.contains_key(&established));
    assert_eq!(
        h.state.read().unwrap().scope_miss(&request()),
        ViewMiss::ScopeAbsent
    );
}

#[test]
fn readiness_diagnostics_distinguish_installation_baseline_and_consumed_progress() {
    use cache::ReadinessGap;
    let mut c = Cache::default();
    let keys = BTreeSet::from([a(1)]);
    assert_eq!(c.readiness_gap(&keys), Some(ReadinessGap::Unsubscribed));
    c.replace_plan(Plan {
        generation: 1,
        accounts: keys.clone(),
    });
    assert_eq!(c.readiness_gap(&keys), Some(ReadinessGap::Installation));
    c.completed(1, 10, Instant::now());
    assert_eq!(c.readiness_gap(&keys), Some(ReadinessGap::Baseline));
    c.baseline(&keys, 11, vec![]).unwrap(); // Proven absent is a valid baseline.
    assert_eq!(c.readiness_gap(&keys), Some(ReadinessGap::BaselineAhead));
    c.completed(1, 11, Instant::now());
    assert_eq!(c.readiness_gap(&keys), None);
    assert!(c
        .view(&keys, 11, 32, Duration::from_secs(5), Instant::now())
        .is_some());
}

#[test]
fn scope_retirement_history_is_bounded_and_does_not_authorize_a_view() {
    let (h, req) = prepared_family();
    let now = Instant::now();
    {
        let mut s = h.state.write().unwrap();
        s.recipes.clear();
        s.remember_retirement(req.scope, diagnostics::RetiredReason::Capacity, now);
        assert_eq!(s.scope_miss(&req), ViewMiss::ScopeEvicted);
        s.remember_retirement(req.scope, diagnostics::RetiredReason::UnreadyDeadline, now);
        assert_eq!(s.scope_miss(&req), ViewMiss::ScopeExpired);
        for n in 0..300 {
            let scope = MaterializationScope::PumpAnchored {
                target_mint: unique_key(1000 + n),
                pump_pool: a(200),
            };
            s.remember_retirement(
                scope,
                diagnostics::RetiredReason::Capacity,
                now + Duration::from_millis(u64::from(n) + 1),
            );
        }
        assert_eq!(s.retired.len(), 256);
        assert_eq!(s.scope_miss(&req), ViewMiss::ScopeAbsent);
    }
    assert!(h.view(&req).is_none());
}

#[tokio::test]
async fn diagnosed_view_miss_is_counted_once_and_retains_fail_closed_gates() {
    let (h, req) = prepared_family();
    {
        let mut s = h.state.write().unwrap();
        let r = s.recipes.get_mut(&req.scope).unwrap();
        r.budget_blocked = true;
        r.account_admitted_at = None;
        r.invalidate(Instant::now());
    }
    let miss = h
        .view_after_catchup_result(&req, 11, Duration::from_millis(500))
        .await
        .unwrap_err();
    assert_eq!(miss, ViewMiss::AccountBudget);
    assert_eq!(h.counters().catchup_waits, 0);
    assert_eq!(h.counters().local_misses, 1);
    assert_eq!(h.state.read().unwrap().miss_reasons[&miss], 1);
    let mut s = h.state.write().unwrap();
    let r = s.recipes.get_mut(&req.scope).unwrap();
    r.budget_blocked = false;
    r.account_admitted_at = Some(Instant::now());
    r.last_check_failure =
        Some(materializer::MaterializationFailureClass::AllMeteoraPoolsHaveEmptyQuoteWindow);
    assert_eq!(s.scope_miss(&req), ViewMiss::ValidationFailed);
}

#[test]
fn protected_cold_scope_residence_cannot_force_an_ordinary_ready_eviction() {
    let mut h = handle();
    h.config.max_routes = 2;
    let now = Instant::now();
    let old = now.checked_sub(Duration::from_secs(60)).unwrap();
    let ready = budget_scope(&h, 1, BTreeSet::from([unique_key(1)]), false);
    budget_scope(&h, 2, BTreeSet::from([unique_key(2)]), false);
    {
        let mut s = h.state.write().unwrap();
        let r = s.recipes.get_mut(&ready).unwrap();
        r.admitted = old;
        r.touched = old;
        r.ready_since = Some((old, 11));
    }
    let mut next = request();
    next.scope = MaterializationScope::PumpAnchored {
        target_mint: a(3),
        pump_pool: a(103),
    };
    h.hint(next.clone(), false);
    assert!(h.state.read().unwrap().recipes.contains_key(&ready));
    assert!(!h.state.read().unwrap().recipes.contains_key(&next.scope));
    assert_eq!(h.counters().admission_deferred, 1);
    // A real current pin retains its ability to displace ordinary scopes.
    h.hint(next.clone(), true);
    assert!(h.state.read().unwrap().recipes.contains_key(&next.scope));
}

#[test]
fn event_baseline_cutoff_survives_retention_but_not_repair_or_readmission() {
    let before = Instant::now();
    let mut c = ready_cache();
    let keys = BTreeSet::from([a(1), a(2)]);
    assert!(!c.baselines_precede(&keys, before));
    let received = Instant::now();
    assert!(c.baselines_precede(&keys, received));
    c.compact();
    c.baseline(&keys, 12, vec![account(1, 12, 0)]).unwrap();
    assert!(c.baselines_precede(&keys, received));
    c.replace_plan(Plan {
        generation: 2,
        accounts: BTreeSet::from([a(1)]),
    });
    assert!(!c.baselines_precede(&keys, received));
    c.replace_plan(Plan {
        generation: 3,
        accounts: keys.clone(),
    });
    c.completed(3, 13, Instant::now());
    c.baseline(&keys, 13, vec![account(1, 13, 0)]).unwrap();
    assert!(!c.baselines_precede(&keys, received));
    assert!(c.baselines_precede(&keys, Instant::now()));
    c.reset();
    assert!(!c.baselines_precede(&keys, Instant::now()));
}

#[test]
fn historical_views_keep_prior_bytes_real_write_slots_and_pre_ingress_seals() {
    let mut cache = ready_cache();
    cache.history.capacity = 32;
    cache.completed(1, 12, Instant::now());
    cache.seal_history();
    cache.compact();
    let received = Instant::now();
    let keys = BTreeSet::from([a(1), a(2)]);
    let first = cache
        .historical(None, 13, received, Duration::from_secs(1), 32, &keys)
        .unwrap()
        .clone();
    assert_eq!(first.slot, 12);
    assert_eq!(
        first.project(&keys).unwrap().accounts[&a(1)]
            .as_ref()
            .unwrap()
            .slot,
        11
    );
    assert!(first.project(&keys).unwrap().accounts[&a(2)].is_none());
    let mut changed = account(1, 13, 8);
    changed.data = vec![99];
    cache.write(changed, false).unwrap();
    cache.completed(1, 13, Instant::now());
    cache.seal_history();
    cache.compact();
    let prior = cache
        .historical(None, 13, received, Duration::from_secs(1), 32, &keys)
        .unwrap();
    assert_eq!(prior.version, first.version);
    assert_eq!(
        prior.project(&keys).unwrap().accounts[&a(1)]
            .as_ref()
            .unwrap()
            .data,
        vec![1]
    );
    // A view sealed during queue waiting cannot retroactively rescue this event.
    assert!(cache
        .historical(
            Some(first.version + 1),
            14,
            received,
            Duration::from_secs(1),
            32,
            &keys
        )
        .is_none());
    assert!(cache
        .historical(None, 12, received, Duration::from_secs(1), 32, &keys)
        .is_none());
    assert!(cache
        .historical(None, 100, received, Duration::from_secs(1), 32, &keys)
        .is_none());
    assert!(cache
        .historical(None, 13, received, Duration::ZERO, 32, &keys)
        .is_none());
    cache.reset();
    assert!(cache.history.views.is_empty());
}

#[test]
fn historical_membership_readd_and_late_repairs_never_inherit_old_proof() {
    let mut cache = ready_cache();
    cache.history.capacity = 32;
    cache.seal_history();
    let received = Instant::now();
    let keys = BTreeSet::from([a(1)]);
    assert!(cache
        .historical(None, 12, received, Duration::from_secs(1), 32, &keys)
        .is_some());
    cache.replace_plan(Plan {
        generation: 2,
        accounts: BTreeSet::from([a(2)]),
    });
    cache.replace_plan(Plan {
        generation: 3,
        accounts: BTreeSet::from([a(1), a(2)]),
    });
    cache.completed(3, 12, Instant::now());
    cache.baseline(&keys, 12, vec![account(1, 12, 0)]).unwrap();
    assert!(cache
        .historical(None, 12, received, Duration::from_secs(1), 32, &keys)
        .is_none());
    assert_eq!(cache.write(account(1, 12, 2), false), Ok(())); // confirmed baseline duplicates are ignored
    assert!(cache.write(account(1, 13, 2), false).is_ok());
    cache.completed(3, 13, Instant::now());
    assert!(matches!(
        cache.write(account(1, 13, 3), false),
        Err(WriteFailure::BehindFence { .. })
    ));
}

#[test]
fn historical_capacity_slots_and_shared_payloads_are_bounded() {
    let mut cache = ready_cache();
    cache.history.capacity = 8;
    for slot in 12..22 {
        cache.completed(1, slot, Instant::now());
        cache.seal_history();
        cache.compact();
    }
    assert_eq!(cache.history.views.len(), 4);
    assert_eq!(
        cache
            .history
            .views
            .iter()
            .map(|v| v.members.len())
            .sum::<usize>(),
        8
    );
    let x = cache.history.views[0].members[&a(1)]
        .account
        .as_ref()
        .unwrap();
    let y = cache.history.views[3].members[&a(1)]
        .account
        .as_ref()
        .unwrap();
    assert!(Arc::ptr_eq(x, y));
    assert!(cache.bytes() >= cache.history.bytes());
    let old_version = cache.history.next_version;
    cache.reset();
    assert_eq!(cache.history.next_version, old_version);
    // Yellowstone mode never allocates history.
    let mut disabled = ready_cache();
    disabled.seal_history();
    assert!(disabled.history.views.is_empty());
}

#[test]
fn prediction_hints_do_not_change_executed_readiness_or_preempt_its_keys() {
    let (h, request) = prepared_family();
    {
        let mut s = h.state.write().unwrap();
        s.cache.history.capacity = 32;
    }
    let before = h.state.read().unwrap().recipes[&request.scope]
        .required
        .clone();
    h.hint_prediction(request.scope.pump_pool(), &[a(150), a(151)]);
    let mut s = h.state.write().unwrap();
    assert_eq!(s.recipes[&request.scope].required, before);
    assert!(s.recipes[&request.scope].prediction_keys.contains(&a(150)));
    let config = PrewarmConfig {
        max_accounts: before.len(),
        ..PrewarmConfig::default()
    };
    let selected = retention::allocate(&mut s, &config, Instant::now());
    assert!(before.is_subset(&selected));
    assert!(!selected.contains(&a(150)));
    assert_eq!(
        background_keys(&s.recipes[&request.scope], &selected),
        before
    );
}

#[test]
fn cold_prediction_is_never_rescued_by_a_view_sealed_after_ingress() {
    use super::prediction::HistoryMiss;
    let h = handle();
    let keys = BTreeSet::from([a(1), a(2)]);
    let received = Instant::now();
    {
        let mut s = h.state.write().unwrap();
        s.cache = ready_cache();
        s.cache.history.capacity = 32;
        s.cache.seal_history();
    }
    assert!(matches!(
        h.prediction_view_result(&keys, None, 12, received, Duration::from_secs(1), 32),
        Err(HistoryMiss::AfterIngress)
    ));
    assert!(h
        .prediction_view(&keys, None, 12, Instant::now(), Duration::from_secs(1), 32)
        .is_some());
    let epoch = h.state.read().unwrap().epoch;
    h.invalidate_authority();
    assert!(!h.valid_epoch(epoch));
    assert!(h
        .prediction_view(&keys, None, 12, Instant::now(), Duration::from_secs(1), 32)
        .is_none());
}

#[test]
fn history_byte_pressure_preserves_the_current_execution_view() {
    let mut cache = ready_cache();
    cache.history.capacity = 16;
    cache.seal_history();
    assert!(cache.bytes() > 1);
    cache.trim_history(1);
    assert!(cache.history.views.is_empty());
    assert_eq!(cache.bytes(), 1);
    assert!(view(&cache, 11).is_some());
}

#[test]
fn delayed_filter_witness_cannot_install_a_new_key_behind_current_progress() {
    let mut c = ready_cache();
    c.completed(1, 20, Instant::now());
    c.replace_plan(Plan {
        generation: 2,
        accounts: BTreeSet::from([a(1), a(2), a(3)]),
    });
    c.completed(2, 15, Instant::now());
    assert!(c.installation_floor(&BTreeSet::from([a(3)])).is_none());
    assert_ne!(c.applied_generation, Some(2));
    c.completed(2, 21, Instant::now());
    assert_eq!(c.installation_floor(&BTreeSet::from([a(3)])), Some(21));
}

#[test]
fn changing_prediction_bins_replaces_the_pool_set_without_unbounded_growth() {
    let (h, req) = prepared_family();
    h.state.write().unwrap().cache.history.capacity = 32;
    let pool = req.scope.pump_pool();
    for b in 100..200 {
        h.hint_prediction(pool, &[pool, a(b)]);
    }
    let s = h.state.read().unwrap();
    let recipe = &s.recipes[&req.scope];
    assert_eq!(recipe.prediction_keys, BTreeSet::from([pool, a(199)]));
    assert_eq!(recipe.prediction_sets.len(), 1);
}

#[test]
fn ordinary_pricing_seeds_and_intent_hints_do_not_remove_each_others_dependencies() {
    use arb_protocol_adapters::{meteora, pump};
    let (h, req) = prepared_family();
    let mut pool = account(2, 11, 0);
    pool.owner = pump::program_id();
    pool.data = vec![0; pump::POOL_PREFIX_LEN];
    pool.data[..8].copy_from_slice(&pump::POOL_DISCRIMINATOR);
    pool.data[43..75].copy_from_slice(&a(1).to_bytes());
    let mut pair = account(3, 11, 0);
    pair.owner = meteora::program_id();
    pair.data = vec![0; meteora::LB_PAIR_PREFIX_LEN];
    pair.data[..8].copy_from_slice(&meteora::LB_PAIR_DISCRIMINATOR);
    pair.data[88..120].copy_from_slice(&a(140).to_bytes());
    pair.data[120..152].copy_from_slice(&a(141).to_bytes());
    {
        let mut s = h.state.write().unwrap();
        s.cache.history.capacity = 32;
        s.cache
            .baseline(&initial_keys(&req), 11, vec![account(1, 11, 0), pool, pair])
            .unwrap();
    }
    h.seed_prediction_dependencies();
    let initial = h.state.read().unwrap().recipes[&req.scope]
        .prediction_keys
        .clone();
    assert!(initial.contains(&a(140)) && initial.contains(&a(141)));
    assert!(
        initial.contains(&meteora::bin_array_address(a(3), 0)),
        "active mark-price Bin must survive dynamic Entry hint replacement"
    );
    // A Pump Entry previously replaced the shared seed and removed DLMM mints.
    h.hint_prediction(req.scope.pump_pool(), &[req.scope.pump_pool(), a(150)]);
    assert!(initial.is_subset(&h.state.read().unwrap().recipes[&req.scope].prediction_keys));
    h.hint_prediction(a(3), &[a(3), a(151)]);
    h.seed_prediction_dependencies();
    let s = h.state.read().unwrap();
    let recipe = &s.recipes[&req.scope];
    assert!(initial.is_subset(&recipe.prediction_keys));
    assert!(recipe.prediction_keys.contains(&a(151)));
    assert!(recipe.prediction_keys.contains(&a(150)));
    // Old dynamic bins can still be replaced without accumulating forever.
    drop(s);
    h.hint_prediction(a(3), &[a(3), a(152)]);
    assert!(!h.state.read().unwrap().recipes[&req.scope]
        .prediction_keys
        .contains(&a(151)));
}

#[test]
fn dependency_diagnostics_distinguish_unretained_budget_and_baseline_without_repair() {
    use super::prediction::DependencyMiss;
    let (mut h, req) = prepared_family();
    let keys = BTreeSet::from([a(250)]);
    assert!(matches!(
        h.dependency_miss(a(251), &keys),
        DependencyMiss::OutsideRetained
    ));
    {
        let mut s = h.state.write().unwrap();
        s.recipes.get_mut(&req.scope).unwrap().account_admitted_at = None;
    }
    assert!(matches!(
        h.dependency_miss(req.scope.pump_pool(), &keys),
        DependencyMiss::ExecutionUnadmitted
    ));
    {
        let mut s = h.state.write().unwrap();
        s.recipes.get_mut(&req.scope).unwrap().account_admitted_at = Some(Instant::now());
    }
    assert!(matches!(
        h.dependency_miss(req.scope.pump_pool(), &keys),
        DependencyMiss::PredictionUnadmitted
    ));
    let mut s = h.state.write().unwrap();
    let mut plan = s.cache.plan.clone();
    plan.generation += 1;
    plan.accounts.insert(a(250));
    s.cache.replace_plan(plan.clone());
    drop(s);
    assert!(matches!(
        h.dependency_miss(req.scope.pump_pool(), &keys),
        DependencyMiss::Installation
    ));
    h.state
        .write()
        .unwrap()
        .cache
        .completed(plan.generation, 12, Instant::now());
    assert!(matches!(
        h.dependency_miss(req.scope.pump_pool(), &keys),
        DependencyMiss::Baseline
    ));
    assert!(h.state.read().unwrap().cache.needs_baseline(&keys));
    h.state.write().unwrap().cache.history.capacity = 32;
    let future = BTreeSet::from([a(249)]);
    h.hint_prediction(req.scope.pump_pool(), &[a(249)]);
    assert!(matches!(
        h.dependency_miss(req.scope.pump_pool(), &future),
        DependencyMiss::PlanPending
    ));
    h.config.max_accounts = h.state.read().unwrap().cache.plan.accounts.len();
    assert!(matches!(
        h.dependency_miss(req.scope.pump_pool(), &future),
        DependencyMiss::PredictionAccountBudget
    ));
}

#[tokio::test]
async fn historical_materialization_uses_evidence_bytes_not_a_new_recipe_dependency() {
    let (h, request) = prepared_family();
    let version = {
        let mut s = h.state.write().unwrap();
        s.cache.history.capacity = 32;
        s.cache.seal_history();
        s.cache.history.views.back().unwrap().version
    };
    let received = Instant::now();
    // Later dependency discovery cannot substitute new bytes or force this
    // historical reader to include unrelated future state.
    h.state
        .write()
        .unwrap()
        .recipes
        .get_mut(&request.scope)
        .unwrap()
        .required
        .insert(a(250));
    let result = h
        .prepare_prediction(
            &request,
            version,
            12,
            received,
            crate::coverage::CoveragePolicy::default(),
            true,
        )
        .await;
    assert!(result.proof.is_some());
    assert!(result.miss.is_none());
    assert!(result.result.is_err()); // malformed fixture is a proven local rejection
    h.invalidate_authority();
    let result = h
        .prepare_prediction(
            &request,
            version,
            12,
            received,
            crate::coverage::CoveragePolicy::default(),
            true,
        )
        .await;
    assert!(result.proof.is_none());
}

#[test]
fn pricing_capacity_follows_pin_priority_after_all_execution_keys() {
    let h = handle();
    h.enable_prediction_history(32).unwrap();
    let (_, cold) = prepared_family();
    let mut pinned = cold.clone();
    pinned.scope = MaterializationScope::PumpAnchored {
        target_mint: a(21),
        pump_pool: a(22),
    };
    h.hint(cold.clone(), false);
    h.hint(pinned.clone(), true);
    h.hint_prediction(cold.scope.pump_pool(), &[a(150)]);
    h.hint_prediction(pinned.scope.pump_pool(), &[a(151), a(152)]);
    let mut s = h.state.write().unwrap();
    let executed: BTreeSet<_> = s
        .recipes
        .values()
        .flat_map(|r| r.required.iter().copied())
        .collect();
    let cfg = PrewarmConfig {
        max_accounts: executed.len() + 2,
        ..PrewarmConfig::default()
    };
    let admitted = retention::allocate(&mut s, &cfg, Instant::now());
    assert!(executed.is_subset(&admitted));
    assert!(admitted.contains(&a(151)) && admitted.contains(&a(152)));
    assert!(!admitted.contains(&a(150)));
    assert_eq!(admitted.len(), cfg.max_accounts);
    s.cache.replace_plan(Plan {
        generation: 1,
        accounts: admitted,
    });
    let budget = s.prediction_budget(cfg.max_accounts);
    assert_eq!(budget.pricing_account_deferred_scopes, 1);
    assert_eq!(budget.known_combined_keys, cfg.max_accounts + 1);
}

#[test]
fn prediction_failure_records_original_missing_keys_and_bounds_evidence() {
    use super::prediction::{DependencyMiss, HistoryMiss};
    let (h, req) = prepared_family();
    {
        let mut s = h.state.write().unwrap();
        s.cache.history.capacity = 64;
        s.cache.seal_history();
    }
    let keys: BTreeSet<_> = (180..200).map(a).collect();
    h.hint_prediction(
        req.scope.pump_pool(),
        &keys.iter().copied().collect::<Vec<_>>(),
    );
    let received = Instant::now();
    let failure = h
        .prediction_view_diagnosed(
            req.scope.pump_pool(),
            &keys,
            12,
            received,
            Duration::from_secs(5),
            32,
        )
        .err()
        .unwrap();
    assert_eq!(failure.reason, HistoryMiss::Dependencies);
    assert_eq!(failure.dependency, Some(DependencyMiss::PlanPending));
    let evidence = failure.evidence.unwrap();
    assert_eq!(evidence.missing_count, 20);
    assert_eq!(evidence.missing_keys.len(), 8);
    assert_eq!(evidence.omitted_keys, 12);
    assert!(evidence
        .missing_keys
        .iter()
        .all(|k| k.current_gap == "unsubscribed"));
    // Repair after original ingress cannot alter the captured evidence or rescue it.
    let mut s = h.state.write().unwrap();
    let mut plan = s.cache.plan.clone();
    plan.generation += 1;
    plan.accounts.extend(&keys);
    s.cache.replace_plan(plan.clone());
    s.cache.completed(plan.generation, 12, Instant::now());
    s.cache.baseline(&keys, 12, vec![]).unwrap();
    s.cache.seal_history();
    drop(s);
    assert!(h
        .prediction_view(&keys, None, 13, received, Duration::from_secs(5), 32)
        .is_none());
    assert!(h
        .prediction_view(&keys, None, 13, Instant::now(), Duration::from_secs(5), 32)
        .is_some());
    assert!(evidence
        .missing_keys
        .iter()
        .all(|k| k.current_gap == "unsubscribed"));
}
