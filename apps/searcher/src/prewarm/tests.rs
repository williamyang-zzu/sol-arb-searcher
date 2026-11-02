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
    for n in 2..=128 {
        c.write(account(1, 12, n), false).unwrap();
    }
    assert!(c.write(account(1, 12, 129), false).is_err());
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
