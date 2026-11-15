use super::*;
use arb_contracts::Address;
use serde_json::Value;

fn header(count: u32) -> Vec<u8> {
    let mut d = super::super::ROUTE_V2.to_vec();
    d.extend(1_000_000_000u64.to_le_bytes());
    d.extend(1u64.to_le_bytes());
    d.extend([0u8; 6]);
    d.extend(count.to_le_bytes());
    d
}
fn fixture() -> Value {
    serde_json::from_str(include_str!(
        "../../../fixtures/jupiter-route-v2-originals.json"
    ))
    .unwrap()
}

#[test]
fn four_route_originals_decode_graphs_without_cpi_and_fifth_is_not_jupiter() {
    let f = fixture();
    let mut count = 0;
    for row in f["rows"].as_array().unwrap() {
        for ix in row["instructions"].as_array().unwrap() {
            if ix["program"] != super::super::program_id().to_string() {
                continue;
            }
            count += 1;
            let d: Vec<_> = ix["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| u8::try_from(v.as_u64().unwrap()).unwrap())
                .collect();
            let p = Plan::decode(&d).unwrap();
            let g = p.graph().unwrap();
            let burst = row["burst"].as_u64().unwrap();
            assert_eq!(p.steps.len(), if burst == 3 { 2 } else { 3 });
            assert_eq!(
                p.platform_fee_bps,
                match burst {
                    2 => 0,
                    5 => 85,
                    _ => 10,
                }
            );
            let selected = if burst == 1 || burst == 5 { 2 } else { 0 };
            assert_eq!(
                g.dependency_closure(&p, selected).unwrap(),
                if burst == 1 {
                    vec![0, 1, 2]
                } else {
                    vec![selected]
                }
            );
            if burst == 1 {
                assert_eq!(p.in_amount, 2_000_000_000_000);
            }
            if burst == 2 {
                assert!(matches!(
                    p.steps[1].swap,
                    Swap::BisonFiMarketBackedV3 { a_to_b: true }
                ));
            }
            if burst == 3 {
                assert_eq!(p.steps[0].bps, 8884);
            }
            if burst == 5 {
                assert_eq!(p.steps[2].bps, 8198);
            }
            for len in 0..d.len() {
                assert!(Plan::decode(&d[..len]).is_err());
            }
            let mut trailing = d;
            trailing.push(0);
            assert_eq!(Plan::decode(&trailing), Err(Error::Trailing));
        }
    }
    assert_eq!(count, 4);
}

// Independent fixture encoder reads the pinned IDL in tests only. Production
// decoding is generated Rust, never a JSON interpreter or a Python hot path.
fn encode_type(t: &Value, types: &[Value], out: &mut Vec<u8>) {
    if let Some(s) = t.as_str() {
        match s {
            "u8" | "bool" => out.push(0),
            "u16" => out.extend([0; 2]),
            "u32" | "bytes" => out.extend([0; 4]),
            "u64" => out.extend([0; 8]),
            "u128" => out.extend([0; 16]),
            _ => panic!("unhandled pinned type"),
        }
    } else if let Some(name) = t["defined"]["name"].as_str() {
        let def = &types.iter().find(|v| v["name"] == name).unwrap()["type"];
        if def["kind"] == "enum" {
            out.push(0);
            if let Some(fields) = def["variants"][0]["fields"].as_array() {
                for f in fields {
                    encode_type(&f["type"], types, out);
                }
            }
        } else {
            for f in def["fields"].as_array().unwrap() {
                encode_type(&f["type"], types, out);
            }
        }
    } else if t.get("vec").is_some() {
        out.extend([0; 4]);
    } else if t.get("option").is_some() {
        out.push(0);
    } else if let Some(a) = t["array"].as_array() {
        for _ in 0..a[1].as_u64().unwrap() {
            encode_type(&a[0], types, out);
        }
    } else {
        panic!("unhandled pinned composite");
    }
}

#[test]
fn every_pinned_swap_variant_consumes_its_exact_payload() {
    let idl: Value =
        serde_json::from_str(include_str!("../../../../../idl/jupiter_aggregator.json")).unwrap();
    let types = idl["types"].as_array().unwrap();
    let variants = types.iter().find(|t| t["name"] == "Swap").unwrap()["type"]["variants"]
        .as_array()
        .unwrap();
    assert_eq!(variants.len(), 211);
    for (tag, v) in variants.iter().enumerate() {
        let mut d = header(1);
        d.push(u8::try_from(tag).unwrap());
        if let Some(fields) = v["fields"].as_array() {
            for f in fields {
                encode_type(&f["type"], types, &mut d);
            }
        }
        d.extend(10_000u16.to_le_bytes());
        d.extend([0, 1]);
        let p = Plan::decode(&d).unwrap_or_else(|e| panic!("{tag} {e:?}"));
        assert_eq!(p.steps[0].swap.name(), v["name"].as_str().unwrap());
        assert_eq!(p.steps[0].bps, 10_000);
        assert_eq!(p.graph().unwrap().terminal, 1);
        // Ensures a tail cannot be mistaken for an unknown enum payload.
        d.push(0);
        assert_eq!(Plan::decode(&d), Err(Error::Trailing));
    }
}

#[test]
fn malformed_fields_and_declared_resource_bombs_fail_closed() {
    let mut d = header(1);
    d.extend([194, 2]);
    d.extend(10_000u16.to_le_bytes());
    d.extend([0, 1]);
    assert_eq!(Plan::decode(&d), Err(Error::Boolean));
    d[34] = 255;
    assert_eq!(Plan::decode(&d), Err(Error::UnknownVariant));
    d = header(u32::MAX);
    assert_eq!(Plan::decode(&d), Err(Error::Budget));
    d = header(1);
    d.push(75);
    d.extend(u32::MAX.to_le_bytes());
    assert_eq!(Plan::decode(&d), Err(Error::Budget));
    d = header(1);
    d.push(47);
    d.extend([0, 2]);
    assert_eq!(Plan::decode(&d), Err(Error::Boolean));
    assert_eq!(Plan::decode(&vec![0; 4097]), Err(Error::Budget));
}

#[test]
fn graph_distinguishes_serial_parallel_merge_and_invalid_topologies() {
    let step = |input, output, bps| Step {
        swap: Swap::Saber,
        bps,
        input,
        output,
    };
    let mut p = Plan::decode(&{
        let mut d = header(1);
        d.push(0);
        d.extend(10_000u16.to_le_bytes());
        d.extend([0, 1]);
        d
    })
    .unwrap();
    p.steps = vec![
        step(0, 1, 6000),
        step(0, 2, 4000),
        step(1, 3, 10_000),
        step(2, 3, 10_000),
        step(3, 4, 10_000),
    ];
    assert_eq!(
        p.graph().unwrap().dependency_closure(&p, 4).unwrap(),
        vec![0, 1, 2, 3, 4]
    );
    assert_eq!(
        p.graph().unwrap().dependency_closure(&p, 2).unwrap(),
        vec![0, 2]
    );
    for steps in [
        vec![step(1, 2, 10_000)],
        vec![step(0, 0, 10_000)],
        vec![step(0, 1, 9000)],
        vec![step(0, 1, 5000), step(0, 2, 5000)],
        vec![step(0, 1, 10_000), step(1, 2, 10_000), step(2, 1, 10_000)],
        vec![step(0, 32, 10_000)],
        vec![step(0, 1, 0)],
    ] {
        p.steps = steps;
        assert_eq!(p.graph(), Err(Error::Graph));
    }
}

#[test]
fn cursor_binding_tracks_known_serial_and_parallel_roles_without_scanning() {
    use binding::{BindError, BoundPlan};
    let fixture = fixture();
    for row in fixture["rows"].as_array().unwrap() {
        for ix in row["instructions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|ix| ix["program"] == super::super::program_id().to_string())
        {
            let a: Vec<_> = ix["accounts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().parse().unwrap())
                .collect();
            let d: Vec<_> = ix["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| u8::try_from(v.as_u64().unwrap()).unwrap())
                .collect();
            let p = Plan::decode(&d).unwrap();
            let b = BoundPlan::bind(&p, &a);
            match row["burst"].as_u64().unwrap() {
                1 => assert!(matches!(b, Err(BindError::Accounts))), // extra unevidenced route tail
                2 => assert!(matches!(b, Err(BindError::UnsupportedDex))),
                3 | 5 => {
                    let b = b.unwrap();
                    let index = b.parallel_pump_buy(&p).unwrap();
                    assert_eq!(index, if row["burst"] == 3 { 0 } else { 2 });
                    assert_eq!(b.steps[index].mints[0].to_string(), row["target_mint"]);
                    let mut bad = a.clone();
                    bad[b.steps[0].accounts.start] = Address::default();
                    assert!(BoundPlan::bind(&p, &bad).is_err());
                    let mut bad = a;
                    bad.push(Address::default());
                    assert!(BoundPlan::bind(&p, &bad).is_err());
                }
                _ => unreachable!(),
            }
        }
    }
}

#[test]
fn nested_dynamic_candidates_and_some_remaining_slices_are_typed_but_not_candidates() {
    let mut d = header(1);
    d.push(146); // DynamicV2, verified independently against pinned IDL in enum sweep.
    d.extend(1u32.to_le_bytes()); // one CandidateSwapWithBps
    d.extend([21, 1]); // BisonFiMarketBackedV3 { a_to_b: true }
    d.extend(10_000u32.to_le_bytes());
    d.extend([1, 1]); // max_split_quote_calls, max_split_candidates
    d.extend(10_000u16.to_le_bytes());
    d.extend([0, 1]);
    let p = Plan::decode(&d).unwrap();
    let Swap::DynamicV2 {
        candidate_swaps,
        max_split_quote_calls,
        max_split_candidates,
    } = &p.steps[0].swap
    else {
        panic!("dynamic");
    };
    assert_eq!((*max_split_quote_calls, *max_split_candidates), (1, 1));
    assert_eq!(candidate_swaps[0].bps, 10_000);
    assert!(matches!(
        candidate_swaps[0].candidate_swap,
        schema::CandidateSwap::BisonFiMarketBackedV3 { a_to_b: true }
    ));
    assert!(!candidate(&d));
    let mut d = header(1);
    d.extend([47, 1, 1]); // WhirlpoolSwapV2 a_to_b, Some
    d.extend(1u32.to_le_bytes());
    d.extend([1, 2]);
    d.extend(10_000u16.to_le_bytes());
    d.extend([0, 1]);
    let p = Plan::decode(&d).unwrap();
    let Swap::WhirlpoolSwapV2 {
        a_to_b,
        remaining_accounts_info: Some(info),
    } = &p.steps[0].swap
    else {
        panic!("option");
    };
    assert!(*a_to_b);
    assert_eq!(info.slices[0].length, 2);
    assert!(!candidate(&d));
}
