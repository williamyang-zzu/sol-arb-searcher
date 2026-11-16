use super::*;
use arb_contracts::Address;
use serde_json::Value;

fn original() -> (Vec<Address>, Vec<u8>) {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../fixtures/okx-predecessor-original.json"
    ))
    .unwrap();
    let ix = &fixture["rows"][0]["instructions"][2];
    (
        ix["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().parse().unwrap())
            .collect(),
        ix["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| u8::try_from(v.as_u64().unwrap()).unwrap())
            .collect(),
    )
}

#[test]
fn original_outer_plan_has_explicit_predecessor_and_no_invented_amount() {
    let (a, d) = original();
    let plan = Plan::decode(&d).unwrap();
    assert_eq!(plan.args.amount_in, 1_166_846_575);
    assert_eq!(plan.args.expect_amount_out, 11_983_880_459_771);
    let bound = binding::predecessor(&plan, &a).unwrap();
    assert_eq!(bound.pump_pool, a[51]);
    assert_eq!(bound.dlmm_pair, a[68]);
    let deps = plan.predecessor_buy().unwrap();
    assert_eq!(
        deps.inputs(),
        [
            AmountDependency::Declared(1_166_846_575),
            AmountDependency::UpstreamShare {
                predecessor: 0,
                bps: 9906
            },
            AmountDependency::UpstreamRemainder {
                predecessor: 0,
                after: 1
            }
        ]
    );
    assert_eq!(deps.allocate(None), Err(Error::MissingOutput));
    assert_eq!(deps.allocate(Some(0)), Err(Error::MissingOutput));
    // Historical executed amounts check allocation only, never produce a quote.
    assert_eq!(
        deps.allocate(Some(16_532_123_357)).unwrap(),
        [1_166_846_575, 16_376_721_397, 155_401_960]
    );
    // Changed live bank output, independently obtained from fixed SBF.
    assert_eq!(
        deps.allocate(Some(16_397_452_004)).unwrap(),
        [1_166_846_575, 16_243_315_955, 154_136_049]
    );
}

#[test]
fn allocation_is_exact_bounded_and_never_uses_the_final_token_quote() {
    let (_, d) = original();
    let mut plan = Plan::decode(&d).unwrap();
    let deps = plan.predecessor_buy().unwrap();
    for output in [107, 1_000_000_001, u64::MAX] {
        let amounts = deps.allocate(Some(output)).unwrap();
        assert_eq!(amounts[1].checked_add(amounts[2]), Some(output));
        assert_eq!(u128::from(amounts[1]), u128::from(output) * 9906 / 10_000);
    }
    assert_eq!(deps.allocate(Some(1)), Err(Error::Arithmetic));
    plan.args.expect_amount_out = u64::MAX;
    assert_eq!(plan.predecessor_buy().unwrap(), deps);
}

#[test]
fn malformed_trailing_unknown_and_allocation_bombs_fail_closed() {
    let (_, d) = original();
    for len in 0..d.len() {
        assert!(Plan::decode(&d[..len]).is_err(), "prefix {len}");
    }
    let mut bad = d.clone();
    bad.push(0);
    assert_eq!(Plan::decode(&bad), Err(Error::Trailing));
    let mut bad = d.clone();
    bad[38] = 255;
    assert_eq!(Plan::decode(&bad), Err(Error::UnknownVariant));
    for offset in [34, 39] {
        let mut bad = d.clone();
        bad[offset..offset + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(Plan::decode(&bad), Err(Error::Budget));
    }
    assert_eq!(Plan::decode(&vec![0; 4097]), Err(Error::Budget));
    let mut bad = d;
    bad[85] = 255;
    assert_eq!(Plan::decode(&bad), Err(Error::UnknownVariant));
}

#[test]
fn syntax_does_not_widen_supported_fee_graph_or_account_bindings() {
    let (a, d) = original();
    let plan = Plan::decode(&d).unwrap();
    for field in [86, 88, 89, 90, 92, 93, 94, 96, 97, 101, 103] {
        let mut bad = d.clone();
        bad[field] ^= 1;
        let parsed = Plan::decode(&bad).unwrap();
        assert!(parsed.predecessor_buy().is_err(), "field {field}");
    }
    for field in [
        3, 4, 6, 7, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 23, 24, 25, 26, 27, 31, 32, 33, 34, 35,
        42, 43, 44, 45, 46, 47, 48, 49, 50, 53, 54, 57, 58, 59, 63, 64, 65, 66, 67, 69, 72, 73, 75,
        76, 77, 78, 79, 82,
    ] {
        let mut bad = a.clone();
        bad[field] = Address::new([211; 32]);
        assert!(binding::predecessor(&plan, &bad).is_err(), "role {field}");
    }
    assert!(binding::predecessor(&plan, &a[..82]).is_err());
}

// Test-only independent encoder follows the pinned JSON layout. No runtime JSON.
fn encode_type(t: &Value, types: &[Value], out: &mut Vec<u8>) {
    if let Some(s) = t.as_str() {
        match s {
            "u8" | "bool" => out.push(0),
            "u16" => out.extend([0; 2]),
            "u32" | "bytes" => out.extend([0; 4]),
            "u64" | "i64" => out.extend([0; 8]),
            "u128" => out.extend([0; 16]),
            "pubkey" => out.extend([0; 32]),
            _ => panic!("pinned primitive {s}"),
        }
    } else if let Some(name) = t["defined"]["name"].as_str() {
        let def = &types.iter().find(|v| v["name"] == name).unwrap()["type"];
        if def["kind"] == "enum" {
            out.push(0);
            encode_fields(&def["variants"][0]["fields"], types, out);
        } else {
            encode_fields(&def["fields"], types, out);
        }
    } else if t.get("vec").is_some() {
        out.extend([0; 4]);
    } else if let Some(a) = t["array"].as_array() {
        for _ in 0..a[1].as_u64().unwrap() {
            encode_type(&a[0], types, out);
        }
    } else {
        panic!("pinned composite {t}");
    }
}
fn encode_fields(fields: &Value, types: &[Value], out: &mut Vec<u8>) {
    if let Some(fields) = fields.as_array() {
        for f in fields {
            encode_type(f.get("type").unwrap_or(f), types, out);
        }
    }
}

#[test]
fn every_official_dex_and_dynamic_candidate_payload_consumes_exact_bytes() {
    let idl: Value =
        serde_json::from_str(include_str!("../../../../../idl/okx_router.json")).unwrap();
    let types = idl["types"].as_array().unwrap();
    for (name, expected) in [("Dex", 153), ("DynamicCandidate", 20)] {
        let variants = types.iter().find(|v| v["name"] == name).unwrap()["type"]["variants"]
            .as_array()
            .unwrap();
        assert_eq!(variants.len(), expected);
        for (i, v) in variants.iter().enumerate() {
            let mut bytes = vec![u8::try_from(i).unwrap()];
            encode_fields(&v["fields"], types, &mut bytes);
            let mut reader = Reader {
                data: &bytes,
                remaining_elements: MAX_ELEMENTS,
            };
            let decoded = if name == "Dex" {
                schema::Dex::decode(&mut reader).unwrap().name()
            } else {
                schema::DynamicCandidate::decode(&mut reader)
                    .unwrap()
                    .name()
            };
            assert_eq!(decoded, v["name"].as_str().unwrap());
            assert!(reader.data.is_empty());
            for len in 0..bytes.len() {
                let mut r = Reader {
                    data: &bytes[..len],
                    remaining_elements: MAX_ELEMENTS,
                };
                assert!(if name == "Dex" {
                    schema::Dex::decode(&mut r).is_err()
                } else {
                    schema::DynamicCandidate::decode(&mut r).is_err()
                });
            }
        }
    }
}

#[test]
fn runtime_classifies_known_dependency_without_issuing_an_intent() {
    let (a, d) = original();
    let result = crate::router::compat::decode(&[crate::router::compat::Instruction {
        program: "proVF4pMXVaYqmy4NjniPh4pqKNfMmsihgd4wdkCX3u"
            .parse()
            .unwrap(),
        accounts: a,
        data: &d,
    }]);
    assert!(matches!(
        result,
        Err(crate::router::compat::Reject::OkxPlan(Error::MissingOutput))
    ));
    assert_eq!(
        Error::MissingOutput.stage(),
        "route-upstream-quote-unavailable"
    );
}
