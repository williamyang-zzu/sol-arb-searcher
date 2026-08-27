//! Normalizes successful protocol swap logs without performing off-chain quotes.

use anyhow::{Context, Result};
use arb_contracts::Address;
use arb_protocol_adapters::{meteora, pump};
use base64::{engine::general_purpose::STANDARD, Engine as _};

pub const ANCHOR_EVENT_CPI_TAG: [u8; 8] = 0x1d9a_cb51_2ea5_45e4_u64.to_le_bytes();

#[derive(Clone, Copy)]
enum InvokedProgram {
    Known(Address),
    Unknown,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SwapObservation {
    Pump {
        slot: u64,
        signature: String,
        pool: Address,
        pool_base_token_reserves: u64,
        pool_quote_token_reserves: u64,
        user_quote_amount: u64,
    },
    Meteora {
        slot: u64,
        signature: String,
        pool: Address,
    },
}

impl SwapObservation {
    #[must_use]
    pub const fn slot(&self) -> u64 {
        match self {
            Self::Pump { slot, .. } | Self::Meteora { slot, .. } => *slot,
        }
    }
}

/// Decodes Anchor event log lines while respecting the runtime invocation stack.
///
/// The caller must first reject failed transactions. A transaction contributes at
/// most one observation per protocol pool; the last event carries the final pool
/// state while the signature remains the activity identity.
///
/// # Errors
///
/// Returns an error when a log emitted by a pinned protocol matches a known swap
/// discriminator but is malformed.
pub fn decode_successful_swap_logs(
    slot: u64,
    signature: &str,
    logs: &[String],
) -> Result<Vec<SwapObservation>> {
    let mut stack: Vec<InvokedProgram> = Vec::new();
    let mut pump_events = std::collections::BTreeMap::new();
    let mut meteora_events = std::collections::BTreeMap::new();
    for line in logs {
        if let Some(program) = invoked_program(line) {
            stack.push(program);
            continue;
        }
        if is_program_exit(line) {
            stack.pop();
            continue;
        }
        let Some(encoded) = line.strip_prefix("Program data: ") else {
            continue;
        };
        let Some(InvokedProgram::Known(program)) = stack.last().copied() else {
            continue;
        };
        if program != pump::program_id() && program != meteora::program_id() {
            continue;
        }
        let data = STANDARD
            .decode(encoded)
            .context("pinned protocol emitted malformed base64 event data")?;
        if program == pump::program_id() {
            if let Some(event) = pump::parse_swap_event(&data)? {
                pump_events.insert(
                    event.pool,
                    SwapObservation::Pump {
                        slot,
                        signature: signature.to_owned(),
                        pool: event.pool,
                        pool_base_token_reserves: event.pool_base_token_reserves,
                        pool_quote_token_reserves: event.pool_quote_token_reserves,
                        user_quote_amount: event.user_quote_amount,
                    },
                );
            }
        } else if let Some(event) = meteora::parse_swap_event(&data)? {
            meteora_events.insert(
                event.lb_pair,
                SwapObservation::Meteora {
                    slot,
                    signature: signature.to_owned(),
                    pool: event.lb_pair,
                },
            );
        }
    }
    Ok(pump_events
        .into_values()
        .chain(meteora_events.into_values())
        .collect())
}

/// Decodes a pinned protocol's Anchor self-CPI event instruction.
///
/// # Errors
///
/// Returns an error when the Anchor event tag is present but the pinned event
/// payload is malformed.
pub fn decode_swap_cpi_event(
    slot: u64,
    signature: &str,
    program: Address,
    instruction_data: &[u8],
) -> Result<Option<SwapObservation>> {
    let Some(event_data) = instruction_data.strip_prefix(&ANCHOR_EVENT_CPI_TAG) else {
        return Ok(None);
    };
    if program == pump::program_id() {
        return Ok(
            pump::parse_swap_event(event_data)?.map(|event| SwapObservation::Pump {
                slot,
                signature: signature.to_owned(),
                pool: event.pool,
                pool_base_token_reserves: event.pool_base_token_reserves,
                pool_quote_token_reserves: event.pool_quote_token_reserves,
                user_quote_amount: event.user_quote_amount,
            }),
        );
    }
    if program == meteora::program_id() {
        return Ok(
            meteora::parse_swap_event(event_data)?.map(|event| SwapObservation::Meteora {
                slot,
                signature: signature.to_owned(),
                pool: event.lb_pair,
            }),
        );
    }
    Ok(None)
}

#[must_use]
pub fn coalesce_swap_observations(
    observations: impl IntoIterator<Item = SwapObservation>,
) -> Vec<SwapObservation> {
    let mut pump = std::collections::BTreeMap::new();
    let mut meteora = std::collections::BTreeMap::new();
    for observation in observations {
        match &observation {
            SwapObservation::Pump { pool, .. } => {
                pump.insert(*pool, observation);
            }
            SwapObservation::Meteora { pool, .. } => {
                meteora.insert(*pool, observation);
            }
        }
    }
    pump.into_values().chain(meteora.into_values()).collect()
}

fn invoked_program(line: &str) -> Option<InvokedProgram> {
    let rest = line.strip_prefix("Program ")?;
    let (address, action) = rest.split_once(' ')?;
    if !action.starts_with("invoke [") {
        return None;
    }
    Some(
        address
            .parse()
            .map_or(InvokedProgram::Unknown, InvokedProgram::Known),
    )
}

fn is_program_exit(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("Program ") else {
        return false;
    };
    rest.contains(" success") || rest.contains(" failed:")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(byte: u8) -> Address {
        Address::new([byte; 32])
    }

    fn pump_event(pool: Address, quote_reserves: u64) -> String {
        let mut data = vec![0; 8 + 14 * 8 + 32];
        data[..8].copy_from_slice(&pump::BUY_EVENT_DISCRIMINATOR);
        data[8 + 5 * 8..8 + 6 * 8].copy_from_slice(&10_u64.to_le_bytes());
        data[8 + 6 * 8..8 + 7 * 8].copy_from_slice(&quote_reserves.to_le_bytes());
        data[8 + 13 * 8..8 + 14 * 8].copy_from_slice(&3_u64.to_le_bytes());
        data[8 + 14 * 8..8 + 14 * 8 + 32].copy_from_slice(&pool.to_bytes());
        format!("Program data: {}", STANDARD.encode(data))
    }

    #[test]
    fn decodes_only_events_emitted_in_the_matching_program_frame() {
        let pool = address(9);
        let logs = vec![
            format!("Program {} invoke [1]", pump::program_id()),
            pump_event(pool, 20),
            format!("Program {} success", pump::program_id()),
        ];
        assert_eq!(
            decode_successful_swap_logs(42, "signature", &logs).unwrap(),
            vec![SwapObservation::Pump {
                slot: 42,
                signature: "signature".to_owned(),
                pool,
                pool_base_token_reserves: 10,
                pool_quote_token_reserves: 20,
                user_quote_amount: 3,
            }]
        );
    }

    #[test]
    fn coalesces_multiple_events_for_the_same_pool_to_the_final_state() {
        let pool = address(9);
        let logs = vec![
            format!("Program {} invoke [1]", pump::program_id()),
            pump_event(pool, 20),
            pump_event(pool, 30),
            format!("Program {} success", pump::program_id()),
        ];
        let observations = decode_successful_swap_logs(42, "signature", &logs).unwrap();
        assert_eq!(observations.len(), 1);
        assert!(matches!(
            &observations[0],
            SwapObservation::Pump {
                pool_quote_token_reserves: 30,
                ..
            }
        ));
    }

    #[test]
    fn decodes_anchor_self_cpi_event_instruction() {
        let pool = address(9);
        let line = pump_event(pool, 20);
        let event = STANDARD
            .decode(line.strip_prefix("Program data: ").unwrap())
            .unwrap();
        let data: Vec<_> = ANCHOR_EVENT_CPI_TAG.into_iter().chain(event).collect();
        assert!(matches!(
            decode_swap_cpi_event(42, "signature", pump::program_id(), &data).unwrap(),
            Some(SwapObservation::Pump { pool: observed, .. }) if observed == pool
        ));
    }
}
