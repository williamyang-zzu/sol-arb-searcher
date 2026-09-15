//! Normalizes successful protocol swap events without performing off-chain quotes.

use std::{collections::HashMap, time::Instant};

use anyhow::{Context, Result};
use arb_contracts::Address;
use arb_protocol_adapters::{meteora, pump};
use base64::{engine::general_purpose::STANDARD, Engine as _};

pub const ANCHOR_EVENT_CPI_TAG: [u8; 8] = 0x1d9a_cb51_2ea5_45e4_u64.to_le_bytes();

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum EventDecodeSource {
    ProgramDataLog,
    AnchorSelfCpi,
}

impl EventDecodeSource {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::ProgramDataLog => "program_data_log",
            Self::AnchorSelfCpi => "anchor_self_cpi",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum EventPayloadShape {
    PinnedExact,
    AppendOnlyExtended,
    Truncated,
    Other,
}

impl EventPayloadShape {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::PinnedExact => "pinned_exact",
            Self::AppendOnlyExtended => "append_only_extended",
            Self::Truncated => "truncated",
            Self::Other => "other",
        }
    }
}

#[derive(Debug)]
pub(crate) struct EventDecodeFailure {
    pub(crate) source_kind: EventDecodeSource,
    pub(crate) payload_shape: EventPayloadShape,
    source: anyhow::Error,
}

impl std::fmt::Display for EventDecodeFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("classified protocol event decode failure")
    }
}

impl std::error::Error for EventDecodeFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.source.as_ref())
    }
}

fn classify_meteora_payload_shape(data: &[u8]) -> EventPayloadShape {
    let expected_len = match data.get(..8) {
        Some(discriminator) if discriminator == meteora::SWAP_EVENT_DISCRIMINATOR => {
            meteora::SWAP_EVENT_LEN
        }
        Some(discriminator) if discriminator == meteora::SWAP2_EVENT_DISCRIMINATOR => {
            meteora::SWAP2_EVENT_LEN
        }
        _ => return EventPayloadShape::Other,
    };
    match data.len().cmp(&expected_len) {
        std::cmp::Ordering::Equal => EventPayloadShape::PinnedExact,
        std::cmp::Ordering::Greater => EventPayloadShape::AppendOnlyExtended,
        std::cmp::Ordering::Less => EventPayloadShape::Truncated,
    }
}

fn decode_meteora_event(
    data: &[u8],
    source_kind: EventDecodeSource,
) -> Result<Option<meteora::MeteoraSwapEvent>> {
    meteora::parse_swap_event(data).map_err(|error| {
        anyhow::Error::new(EventDecodeFailure {
            source_kind,
            payload_shape: classify_meteora_payload_shape(data),
            source: error.into(),
        })
    })
}

fn decode_pump_event(
    data: &[u8],
    source_kind: EventDecodeSource,
) -> Result<Option<pump::PumpSwapEvent>> {
    pump::parse_swap_event(data).map_err(|error| {
        anyhow::Error::new(EventDecodeFailure {
            source_kind,
            payload_shape: EventPayloadShape::Other,
            source: error.into(),
        })
    })
}

#[derive(Debug, Default)]
pub(crate) struct SwapDecodeBatch {
    pub(crate) observations: Vec<SwapObservation>,
    pub(crate) rejected_events: Vec<anyhow::Error>,
}

#[derive(Clone, Copy)]
enum InvokedProgram {
    Known(Address),
    Unknown,
}

/// Stable identity for one protocol event inside one successful transaction.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct SwapEventId {
    pub signature: String,
    pub transaction_index: u64,
    pub event_ordinal: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SwapObservation {
    Pump {
        slot: u64,
        ingress_observed_at: Instant,
        id: SwapEventId,
        pool: Address,
        kind: pump::PumpSwapKind,
        base_amount: u64,
        quote_amount: u64,
        pool_quote_reserve_delta: u64,
        pool_base_token_reserves: u64,
        pool_quote_token_reserves: u64,
        virtual_quote_reserves: Option<i128>,
    },
    Meteora {
        slot: u64,
        ingress_observed_at: Instant,
        id: SwapEventId,
        pool: Address,
        kind: meteora::MeteoraSwapKind,
        start_bin_id: i32,
        end_bin_id: i32,
        swap_for_y: bool,
        consumed_amount_in: u64,
        amount_out: u64,
        fee_bps: u128,
        mm_fee: u64,
        protocol_fee: u64,
        limit_order_fee: u64,
        host_fee: u64,
        fees_on_input: Option<bool>,
        fees_on_token_x: Option<bool>,
    },
}

impl SwapObservation {
    #[must_use]
    pub const fn slot(&self) -> u64 {
        match self {
            Self::Pump { slot, .. } | Self::Meteora { slot, .. } => *slot,
        }
    }

    #[must_use]
    pub const fn ingress_observed_at(&self) -> Instant {
        match self {
            Self::Pump {
                ingress_observed_at,
                ..
            }
            | Self::Meteora {
                ingress_observed_at,
                ..
            } => *ingress_observed_at,
        }
    }

    #[must_use]
    pub const fn pool(&self) -> Address {
        match self {
            Self::Pump { pool, .. } | Self::Meteora { pool, .. } => *pool,
        }
    }

    #[must_use]
    pub const fn is_pump(&self) -> bool {
        matches!(self, Self::Pump { .. })
    }
}

/// Decodes every pinned Anchor swap event emitted in the matching runtime frame.
///
/// The caller must first reject failed transactions. Multiple real swaps in one
/// transaction remain separate observations; no pool-level coalescing occurs.
///
/// # Errors
///
/// Returns an error when a matching event is malformed.
pub fn decode_successful_swap_logs(
    slot: u64,
    transaction_index: u64,
    ingress_observed_at: Instant,
    signature: &str,
    logs: &[String],
) -> Result<Vec<SwapObservation>> {
    let mut batch = decode_successful_swap_logs_isolated(
        slot,
        transaction_index,
        ingress_observed_at,
        signature,
        logs,
    );
    if batch.rejected_events.is_empty() {
        Ok(batch.observations)
    } else {
        Err(batch.rejected_events.remove(0))
    }
}

/// Decodes pinned Anchor swap events independently so one malformed event
/// cannot suppress other valid events from the same successful transaction.
#[allow(clippy::too_many_lines)] // Keep frame scoping and event rejection adjacent and auditable.
pub(crate) fn decode_successful_swap_logs_isolated(
    slot: u64,
    transaction_index: u64,
    ingress_observed_at: Instant,
    signature: &str,
    logs: &[String],
) -> SwapDecodeBatch {
    let mut stack: Vec<(InvokedProgram, u64)> = Vec::new();
    let mut observations = Vec::new();
    let mut rejected_events = Vec::new();
    let mut next_call_scope = 0_u64;
    let mut event_ordinal = 0_u32;
    for line in logs {
        if let Some(program) = invoked_program(line) {
            stack.push((program, next_call_scope));
            next_call_scope = next_call_scope.saturating_add(1);
            continue;
        }
        if is_program_exit(line) {
            stack.pop();
            continue;
        }
        let Some(encoded) = line.strip_prefix("Program data: ") else {
            continue;
        };
        let Some((InvokedProgram::Known(program), call_scope)) = stack.last().copied() else {
            continue;
        };
        if program != pump::program_id() && program != meteora::program_id() {
            continue;
        }
        let data = match STANDARD
            .decode(encoded)
            .context("pinned protocol emitted malformed base64 event data")
        {
            Ok(data) => data,
            Err(error) => {
                rejected_events.push(anyhow::Error::new(EventDecodeFailure {
                    source_kind: EventDecodeSource::ProgramDataLog,
                    payload_shape: EventPayloadShape::Other,
                    source: error,
                }));
                event_ordinal = event_ordinal.saturating_add(1);
                continue;
            }
        };
        let id = SwapEventId {
            signature: signature.to_owned(),
            transaction_index,
            event_ordinal,
        };
        let observation = if program == pump::program_id() {
            decode_pump_event(&data, EventDecodeSource::ProgramDataLog).map(|event| {
                event.map(|event| SwapObservation::Pump {
                    slot,
                    ingress_observed_at,
                    id,
                    pool: event.pool,
                    kind: event.kind,
                    base_amount: event.base_amount,
                    quote_amount: event.quote_amount,
                    pool_quote_reserve_delta: event.pool_quote_reserve_delta,
                    pool_base_token_reserves: event.pool_base_token_reserves,
                    pool_quote_token_reserves: event.pool_quote_token_reserves,
                    virtual_quote_reserves: event.virtual_quote_reserves,
                })
            })
        } else {
            decode_meteora_event(&data, EventDecodeSource::ProgramDataLog).and_then(|event| {
                event
                    .map(|event| {
                        Ok::<_, arb_protocol_adapters::meteora::MeteoraDecodeError>(
                            SwapObservation::Meteora {
                                slot,
                                ingress_observed_at,
                                id,
                                pool: event.lb_pair,
                                kind: event.kind,
                                start_bin_id: event.start_bin_id,
                                end_bin_id: event.end_bin_id,
                                swap_for_y: event.swap_for_y,
                                consumed_amount_in: event.consumed_amount_in()?,
                                amount_out: event.amount_out,
                                fee_bps: event.fee_bps,
                                mm_fee: event.mm_fee,
                                protocol_fee: event.protocol_fee,
                                limit_order_fee: event.limit_order_fee,
                                host_fee: event.host_fee,
                                fees_on_input: event.fees_on_input,
                                fees_on_token_x: event.fees_on_token_x,
                            },
                        )
                    })
                    .transpose()
                    .map_err(Into::into)
            })
        };
        let observation = match observation {
            Ok(observation) => observation,
            Err(error) => {
                rejected_events.push(error);
                event_ordinal = event_ordinal.saturating_add(1);
                continue;
            }
        };
        if let Some(observation) = observation {
            let event_scope = (!observation.is_pump()).then(|| {
                stack
                    .iter()
                    .rev()
                    .filter_map(|(frame, scope)| match frame {
                        InvokedProgram::Known(frame_program) if *frame_program == program => {
                            Some(*scope)
                        }
                        _ => None,
                    })
                    .nth(1)
                    .unwrap_or(call_scope)
            });
            observations.push((event_scope, observation));
            event_ordinal = event_ordinal.saturating_add(1);
        }
    }
    SwapDecodeBatch {
        observations: prefer_meteora_swap2_per_call(observations),
        rejected_events,
    }
}

/// Decodes one pinned protocol Anchor self-CPI event instruction.
///
/// # Errors
///
/// Returns an error when the Anchor event tag is present but the payload is malformed.
pub fn decode_swap_cpi_event(
    slot: u64,
    transaction_index: u64,
    ingress_observed_at: Instant,
    signature: &str,
    event_ordinal: u32,
    program: Address,
    instruction_data: &[u8],
) -> Result<Option<SwapObservation>> {
    let Some(event_data) = instruction_data.strip_prefix(&ANCHOR_EVENT_CPI_TAG) else {
        return Ok(None);
    };
    let id = SwapEventId {
        signature: signature.to_owned(),
        transaction_index,
        event_ordinal,
    };
    if program == pump::program_id() {
        return Ok(
            decode_pump_event(event_data, EventDecodeSource::AnchorSelfCpi)?.map(|event| {
                SwapObservation::Pump {
                    slot,
                    ingress_observed_at,
                    id,
                    pool: event.pool,
                    kind: event.kind,
                    base_amount: event.base_amount,
                    quote_amount: event.quote_amount,
                    pool_quote_reserve_delta: event.pool_quote_reserve_delta,
                    pool_base_token_reserves: event.pool_base_token_reserves,
                    pool_quote_token_reserves: event.pool_quote_token_reserves,
                    virtual_quote_reserves: event.virtual_quote_reserves,
                }
            }),
        );
    }
    if program == meteora::program_id() {
        return decode_meteora_event(event_data, EventDecodeSource::AnchorSelfCpi)?
            .map(|event| {
                Ok(SwapObservation::Meteora {
                    slot,
                    ingress_observed_at,
                    id,
                    pool: event.lb_pair,
                    kind: event.kind,
                    start_bin_id: event.start_bin_id,
                    end_bin_id: event.end_bin_id,
                    swap_for_y: event.swap_for_y,
                    consumed_amount_in: event.consumed_amount_in()?,
                    amount_out: event.amount_out,
                    fee_bps: event.fee_bps,
                    mm_fee: event.mm_fee,
                    protocol_fee: event.protocol_fee,
                    limit_order_fee: event.limit_order_fee,
                    host_fee: event.host_fee,
                    fees_on_input: event.fees_on_input,
                    fees_on_token_x: event.fees_on_token_x,
                })
            })
            .transpose();
    }
    Ok(None)
}

/// Keeps one Meteora swap observation per concrete invocation when both the
/// legacy `Swap` event and the richer `Swap2Evt` describe that invocation.
/// Pump observations and unscoped Meteora observations are never coalesced.
pub(crate) fn prefer_meteora_swap2_per_call(
    observations: Vec<(Option<u64>, SwapObservation)>,
) -> Vec<SwapObservation> {
    let mut output = Vec::with_capacity(observations.len());
    let mut scoped_meteora: HashMap<u64, usize> = HashMap::new();
    for (scope, observation) in observations {
        let SwapObservation::Meteora { kind, .. } = &observation else {
            output.push(observation);
            continue;
        };
        let Some(scope) = scope else {
            output.push(observation);
            continue;
        };
        let Some(existing_index) = scoped_meteora.get(&scope).copied() else {
            scoped_meteora.insert(scope, output.len());
            output.push(observation);
            continue;
        };
        let existing_kind = match &output[existing_index] {
            SwapObservation::Meteora { kind, .. } => *kind,
            SwapObservation::Pump { .. } => unreachable!("scope indexes only Meteora events"),
        };
        match (existing_kind, *kind) {
            (meteora::MeteoraSwapKind::Swap, meteora::MeteoraSwapKind::Swap2) => {
                output[existing_index] = observation;
            }
            (meteora::MeteoraSwapKind::Swap2, meteora::MeteoraSwapKind::Swap) => {}
            _ => output.push(observation),
        }
    }
    output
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
        pump_event_with_base_amount(pool, quote_reserves, 4)
    }

    fn pump_event_with_base_amount(pool: Address, quote_reserves: u64, base_amount: u64) -> String {
        let mut data = vec![0; 8 + 14 * 8 + 32];
        data[..8].copy_from_slice(&pump::BUY_EVENT_DISCRIMINATOR);
        data[16..24].copy_from_slice(&base_amount.to_le_bytes());
        data[8 + 5 * 8..8 + 6 * 8].copy_from_slice(&10_u64.to_le_bytes());
        data[8 + 6 * 8..8 + 7 * 8].copy_from_slice(&quote_reserves.to_le_bytes());
        data[8 + 12 * 8..8 + 13 * 8].copy_from_slice(&2_u64.to_le_bytes());
        data[8 + 13 * 8..8 + 14 * 8].copy_from_slice(&3_u64.to_le_bytes());
        data[8 + 14 * 8..8 + 14 * 8 + 32].copy_from_slice(&pool.to_bytes());
        format!("Program data: {}", STANDARD.encode(data))
    }

    fn meteora_event(kind: meteora::MeteoraSwapKind, pool: Address) -> String {
        let (mut data, discriminator) = match kind {
            meteora::MeteoraSwapKind::Swap => (
                vec![0; meteora::SWAP_EVENT_LEN],
                meteora::SWAP_EVENT_DISCRIMINATOR,
            ),
            meteora::MeteoraSwapKind::Swap2 => (
                vec![0; meteora::SWAP2_EVENT_LEN],
                meteora::SWAP2_EVENT_DISCRIMINATOR,
            ),
        };
        data[..8].copy_from_slice(&discriminator);
        data[8..40].copy_from_slice(&pool.to_bytes());
        data[72..76].copy_from_slice(&(-351_i32).to_le_bytes());
        data[76..80].copy_from_slice(&(-351_i32).to_le_bytes());
        match kind {
            meteora::MeteoraSwapKind::Swap => {
                data[80..88].copy_from_slice(&10_u64.to_le_bytes());
                data[88..96].copy_from_slice(&9_u64.to_le_bytes());
                data[96] = 1;
            }
            meteora::MeteoraSwapKind::Swap2 => {
                data[80] = 1;
                data[97..105].copy_from_slice(&10_u64.to_le_bytes());
                data[113..121].copy_from_slice(&9_u64.to_le_bytes());
            }
        }
        format!("Program data: {}", STANDARD.encode(data))
    }

    #[test]
    fn preserves_multiple_events_for_the_same_pool() {
        let now = Instant::now();
        let pool = address(9);
        let logs = vec![
            format!("Program {} invoke [1]", pump::program_id()),
            pump_event(pool, 20),
            pump_event(pool, 30),
            format!("Program {} success", pump::program_id()),
        ];
        let observations = decode_successful_swap_logs(42, 7, now, "signature", &logs).unwrap();
        assert_eq!(observations.len(), 2);
        assert!(matches!(
            &observations[1],
            SwapObservation::Pump {
                pool_quote_token_reserves: 30,
                id: SwapEventId {
                    event_ordinal: 1,
                    ..
                },
                ..
            }
        ));
    }

    #[test]
    fn isolated_log_decode_keeps_valid_event_after_malformed_pump_event() {
        let now = Instant::now();
        let pool = address(9);
        let logs = vec![
            format!("Program {} invoke [1]", pump::program_id()),
            pump_event_with_base_amount(pool, 20, 0),
            pump_event(pool, 30),
            format!("Program {} success", pump::program_id()),
        ];

        let batch = decode_successful_swap_logs_isolated(42, 7, now, "signature", &logs);

        assert_eq!(batch.rejected_events.len(), 1);
        let classified = batch.rejected_events[0]
            .downcast_ref::<EventDecodeFailure>()
            .unwrap();
        assert_eq!(classified.source_kind, EventDecodeSource::ProgramDataLog);
        assert_eq!(batch.observations.len(), 1);
        assert!(matches!(
            &batch.observations[0],
            SwapObservation::Pump {
                pool_quote_token_reserves: 30,
                id: SwapEventId {
                    event_ordinal: 1,
                    ..
                },
                ..
            }
        ));
    }

    #[test]
    fn strict_log_decode_remains_fail_closed_for_malformed_event() {
        let now = Instant::now();
        let pool = address(9);
        let logs = vec![
            format!("Program {} invoke [1]", pump::program_id()),
            pump_event_with_base_amount(pool, 20, 0),
            pump_event(pool, 30),
            format!("Program {} success", pump::program_id()),
        ];

        assert!(decode_successful_swap_logs(42, 7, now, "signature", &logs).is_err());
    }

    #[test]
    fn log_fallback_prefers_swap2_within_one_meteora_invocation() {
        let now = Instant::now();
        let pool = address(9);
        let logs = vec![
            format!("Program {} invoke [1]", meteora::program_id()),
            format!("Program {} invoke [2]", meteora::program_id()),
            meteora_event(meteora::MeteoraSwapKind::Swap, pool),
            format!("Program {} success", meteora::program_id()),
            format!("Program {} invoke [2]", meteora::program_id()),
            meteora_event(meteora::MeteoraSwapKind::Swap2, pool),
            format!("Program {} success", meteora::program_id()),
            format!("Program {} success", meteora::program_id()),
        ];
        let observations = decode_successful_swap_logs(42, 7, now, "signature", &logs).unwrap();
        assert_eq!(observations.len(), 1);
        assert!(matches!(
            observations[0],
            SwapObservation::Meteora {
                kind: meteora::MeteoraSwapKind::Swap2,
                start_bin_id: -351,
                end_bin_id: -351,
                ..
            }
        ));
    }

    #[test]
    fn normalization_preserves_distinct_meteora_invocations() {
        let now = Instant::now();
        let pool = address(9);
        let mut observations = Vec::new();
        for scope in 1..=2_u64 {
            for (ordinal, kind) in [
                meteora::MeteoraSwapKind::Swap,
                meteora::MeteoraSwapKind::Swap2,
            ]
            .into_iter()
            .enumerate()
            {
                observations.push((
                    Some(scope),
                    SwapObservation::Meteora {
                        slot: 42,
                        ingress_observed_at: now,
                        id: SwapEventId {
                            signature: "signature".to_owned(),
                            transaction_index: 7,
                            event_ordinal: u32::try_from(scope * 2)
                                .unwrap()
                                .saturating_add(u32::try_from(ordinal).unwrap()),
                        },
                        pool,
                        kind,
                        start_bin_id: -351,
                        end_bin_id: -351,
                        swap_for_y: true,
                        consumed_amount_in: 10,
                        amount_out: 9,
                        fee_bps: 0,
                        mm_fee: 0,
                        protocol_fee: 0,
                        limit_order_fee: 0,
                        host_fee: 0,
                        fees_on_input: Some(true),
                        fees_on_token_x: Some(true),
                    },
                ));
            }
        }
        let normalized = prefer_meteora_swap2_per_call(observations);
        assert_eq!(normalized.len(), 2);
        assert!(normalized.iter().all(|event| matches!(
            event,
            SwapObservation::Meteora {
                kind: meteora::MeteoraSwapKind::Swap2,
                ..
            }
        )));
    }

    #[test]
    fn decodes_anchor_self_cpi_event_instruction() {
        let now = Instant::now();
        let pool = address(9);
        let line = pump_event(pool, 20);
        let event = STANDARD
            .decode(line.strip_prefix("Program data: ").unwrap())
            .unwrap();
        let data: Vec<_> = ANCHOR_EVENT_CPI_TAG.into_iter().chain(event).collect();
        assert!(matches!(
            decode_swap_cpi_event(42, 3, now, "signature", 5, pump::program_id(), &data).unwrap(),
            Some(SwapObservation::Pump { pool: observed, id, .. })
                if observed == pool && id.transaction_index == 3 && id.event_ordinal == 5
        ));
    }

    #[test]
    fn classifies_meteora_swap2_envelope_without_exposing_payload() {
        let mut event = vec![0; meteora::SWAP2_EVENT_LEN];
        event[..8].copy_from_slice(&meteora::SWAP2_EVENT_DISCRIMINATOR);
        event[80] = 1;
        event[97..105].copy_from_slice(&0_u64.to_le_bytes());
        event[105..113].copy_from_slice(&2_u64.to_le_bytes());
        event[113..121].copy_from_slice(&1_u64.to_le_bytes());
        let error = decode_meteora_event(&event, EventDecodeSource::AnchorSelfCpi).unwrap_err();
        let classified = error.downcast_ref::<EventDecodeFailure>().unwrap();
        assert_eq!(classified.source_kind, EventDecodeSource::AnchorSelfCpi);
        assert_eq!(classified.payload_shape, EventPayloadShape::PinnedExact);
        assert_eq!(
            classified.to_string(),
            "classified protocol event decode failure"
        );
    }
}
