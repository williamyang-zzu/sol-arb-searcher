//! Fixed-deployment, single-Swap input profiles. See protocol-versions.lock.
//! Execution metadata is evidence for fixtures, never an input to this decoder.
mod compact_buy;
mod dflow;
mod extended_buy;
mod isolated_buy;
mod limit_sell;
mod okx;
mod parallel;
mod sell_v2;
mod split_prep;
#[cfg(test)]
mod tests;
pub use compact_buy::is_buy_exact_quote_v2;
pub use dflow::PROGRAM as DFLOW;
pub use okx::PROGRAM as OKX;
pub use sell_v2::{is_fee_sell_plan, is_sell_v2};
pub use split_prep::is_supported_split_plan;
pub const STBOT: &str = "Stbot61LkCD5HE4p1TDtYRt9bzkjX81pKrshZz4Awny";
use super::plan;
use crate::{
    impact::{
        ImpactError, ImpactMovement, PredictedImpact, SwapIntent, PUMP_BUY_EXACT_QUOTE, PUMP_SELL,
    },
    impact_layout as layout, impact_math as math,
    large_trade::{wsol, PoolIntent, RoutedIntent, RouterProfile, TargetIntent},
    pump, token, AccountSnapshot,
};
use arb_contracts::{Address, TriggerVenue};
use solana_pubkey::Pubkey;

pub const PUMP_APP: &str = "6Vo3245eszAb5wuqEMw8mGdbfRUdKbHhDHP5LcaGuTAB";
pub const AXIOM: &str = "FLASHX8DrLbgeR8FcfNV1F5krxYcYMUdBkrP1EPBtxB9";
const APP_SELL: [u8; 8] = [175, 5, 25, 129, 160, 216, 56, 157];

/// Bounded local classifications, without arbitrary provider or instruction text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reject {
    Instruction,
    Accounts,
    Envelope,
    Fee,
    UnsupportedProtocol,
    BalanceDependentInput,
    Plan(super::route_v2::Error),
    OkxPlan(super::okx_plan::Error),
    AccountBinding,
    Dependency,
}
impl Reject {
    #[must_use]
    pub const fn stage(self) -> &'static str {
        match self {
            Self::Instruction => "route-instruction-unsupported",
            Self::Accounts => "route-account-layout",
            Self::Envelope => "route-envelope-unsupported",
            Self::Fee => "route-fee-unsupported",
            Self::UnsupportedProtocol => "route-protocol-unsupported",
            Self::BalanceDependentInput => "route-balance-dependent-input",
            Self::Plan(error) => error.stage(),
            Self::OkxPlan(error) => error.stage(),
            Self::AccountBinding => "route-account-binding-unsupported",
            Self::Dependency => "route-dependency-unsupported",
        }
    }
}

pub struct Instruction<'a> {
    pub program: Address,
    pub accounts: Vec<Address>,
    pub data: &'a [u8],
}

pub struct Attributed {
    pub instruction_index: usize,
    pub consumed: Vec<usize>,
    pub intent: TargetIntent,
}

#[must_use]
pub fn is_wrapper(program: Address) -> bool {
    static IDS: std::sync::OnceLock<[Address; 5]> = std::sync::OnceLock::new();
    IDS.get_or_init(|| {
        [
            address(PUMP_APP),
            address(AXIOM),
            address(STBOT),
            address(OKX),
            address(DFLOW),
        ]
    })
    .contains(&program)
}

#[must_use]
pub fn is_isolation_wrapper(program: Address) -> bool {
    program == address(isolated_buy::RAYDIUM)
}

/// Interpret only the pinned complete profiles; unknown combinations fail closed.
/// # Errors
/// Unknown opcodes, multiple swaps, account mismatches and unmodelled fees reject.
#[allow(clippy::too_many_lines)] // Keep old dispatch unchanged; new branches delegate to isolated adapters.
pub fn decode(instructions: &[Instruction<'_>]) -> Result<Attributed, Reject> {
    if instructions.is_empty() || instructions.len() > 64 {
        return Err(Reject::Envelope);
    }
    if instructions.iter().any(|ix| ix.program == address(DFLOW)) {
        return dflow::decode(instructions);
    }
    if instructions.iter().any(|ix| ix.program == address(OKX)) {
        return okx::decode(instructions);
    }
    if instructions.iter().any(|ix| ix.program == address(STBOT)) {
        return split_prep::stbot(instructions);
    }
    if instructions
        .iter()
        .any(|ix| ix.program == address(isolated_buy::RAYDIUM))
    {
        return isolated_buy::decode(instructions);
    }
    if instructions
        .iter()
        .any(|ix| ix.program == pump::program_id() && is_sell_v2(ix.data))
    {
        return sell_v2::direct_envelope(instructions);
    }
    if instructions
        .iter()
        .any(|ix| ix.program == pump::program_id() && is_buy_exact_quote_v2(ix.data))
    {
        return compact_buy::direct_envelope(instructions);
    }
    let wrappers = instructions
        .iter()
        .enumerate()
        .filter(|(_, ix)| is_wrapper(ix.program))
        .collect::<Vec<_>>();
    if wrappers.is_empty() {
        let calls = instructions
            .iter()
            .enumerate()
            .filter(|(_, ix)| ix.program == super::program_id())
            .collect::<Vec<_>>();
        let [(index, ix)] = calls.as_slice() else {
            return Err(Reject::Envelope);
        };
        return Ok(Attributed {
            instruction_index: *index,
            consumed: vec![*index],
            intent: if is_fee_sell_plan(ix.data) {
                sell_v2::jupiter(&ix.accounts, ix.data)?
            } else if is_supported_split_plan(ix.data) {
                split_prep::jupiter_pump_leg(&ix.accounts, ix.data)?
            } else if ix.accounts.len() == 30 && ix.data.len() == 40 {
                compact_jupiter(&ix.accounts, ix.data)?
            } else {
                let plan = super::route_v2::Plan::decode(ix.data).map_err(Reject::Plan)?;
                plan.graph().map_err(Reject::Plan)?;
                let bound = super::route_v2::binding::BoundPlan::bind(&plan, &ix.accounts)
                    .map_err(|error| match error {
                        super::route_v2::binding::BindError::Plan(e) => Reject::Plan(e),
                        super::route_v2::binding::BindError::Accounts => Reject::Accounts,
                        super::route_v2::binding::BindError::UnsupportedDex => {
                            Reject::AccountBinding
                        }
                    })?;
                parallel::decode(&ix.accounts, &plan, &bound)?
            },
        });
    }
    if wrappers[0].1.program == address(PUMP_APP) {
        let [(index, ix)] = wrappers.as_slice() else {
            return Err(Reject::Envelope);
        };
        return Ok(Attributed {
            instruction_index: *index,
            consumed: vec![*index],
            intent: if ix.data.starts_with(&limit_sell::EXECUTE) {
                limit_sell::decode(&ix.accounts, ix.data)?
            } else {
                app_sell(&ix.accounts, ix.data)?
            },
        });
    }
    let [(setup_index, setup), (index, ix)] = wrappers.as_slice() else {
        return Err(Reject::Envelope);
    };
    if setup.program != address(AXIOM) || ix.program != address(AXIOM) {
        return Err(Reject::Envelope);
    }
    if ix.data.len() == 23 && ix.data[17..] == [0, 2, 53, 0, 50, 0] {
        let intent = axiom_buy(&ix.accounts, ix.data)?;
        let amount = read(ix.data, 1)?;
        let mut expected_setup = vec![1];
        expected_setup.extend(amount.to_le_bytes());
        expected_setup.push(254);
        if *setup_index >= *index
            || setup.data != expected_setup
            || setup.accounts
                != [
                    ix.accounts[12],
                    ix.accounts[7],
                    wsol(),
                    token::legacy_program_id(),
                    system(),
                ]
        {
            return Err(Reject::Envelope);
        }
        return Ok(Attributed {
            instruction_index: *index,
            consumed: vec![*setup_index, *index],
            intent,
        });
    }
    if extended_buy::is_branch(ix.data) {
        if *setup_index >= *index {
            return Err(Reject::Envelope);
        }
        return Ok(Attributed {
            instruction_index: *index,
            consumed: vec![*setup_index, *index],
            intent: extended_buy::decode(&ix.accounts, ix.data, &setup.accounts, setup.data)?,
        });
    }
    let intent = axiom_sell(&ix.accounts, ix.data)?;
    // Pinned WSOL setup and sell must refer to the same user/output account.
    if setup.data != [1, 0, 0, 0, 0, 0, 0, 0, 0, 253]
        || setup.accounts.len() != 5
        || setup.accounts
            != [
                ix.accounts[12],
                ix.accounts[7],
                wsol(),
                token::legacy_program_id(),
                system(),
            ]
    {
        return Err(Reject::Envelope);
    }
    Ok(Attributed {
        instruction_index: *index,
        consumed: vec![*setup_index, *index],
        intent,
    })
}

fn app_sell(a: &[Address], d: &[u8]) -> Result<TargetIntent, Reject> {
    if d.len() != 26 || d[..8] != APP_SELL || d[24..] != [0, 0] {
        return Err(Reject::Instruction);
    }
    if a.len() != 35
        || a[4] != wsol()
        || a[12] != token::legacy_program_id()
        || a[13] != system()
        || a[14] != address("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL")
        || a[16] != pump::program_id()
        || a[23] != fee_program()
        || a[24] != token::legacy_program_id()
        || a[28] != a[6]
        || !supported_token(a[11])
    {
        return Err(Reject::Accounts);
    }
    let mut projection = vec![Address::default(); 23];
    projection[..19].copy_from_slice(&a[..19]);
    projection[19] = a[22];
    projection[20] = a[23];
    pump_projection(
        projection,
        read(d, 8)?,
        read(d, 16)?,
        false,
        RouterProfile::PumpAppSell,
    )
}

fn axiom_sell(a: &[Address], d: &[u8]) -> Result<TargetIntent, Reject> {
    if d.len() != 23 || d[0] != 0 || d[17..] != [1, 2, 53, 0, 50, 60] {
        return Err(Reject::Instruction);
    }
    if a.len() != 32
        || [a[4], a[23], a[26], a[31]] != [address(AXIOM); 4]
        || a[5] != pump::program_id()
        || a[22] != pump::program_id()
        || a[0] != a[11]
        || a[1] != a[7]
        || a[10] != wsol()
        || !supported_token(a[15])
        || a[16] != token::legacy_program_id()
        || a[17] != system()
        || read(d, 9)? == 0
    {
        return Err(Reject::Accounts);
    }
    let mut projection = vec![Address::default(); 23];
    projection[..9].copy_from_slice(&a[6..15]);
    projection[11] = a[15];
    projection[12] = a[16];
    projection[19] = a[19];
    projection[20] = fee_program();
    // This evidenced branch forwards an exact input with inner minimum=1.
    // Its outer post-Swap checks do not prove whole-transaction success.
    pump_projection(
        projection,
        read(d, 1)?,
        1,
        false,
        RouterProfile::AxiomPumpSell,
    )
}

// Evidenced exact-quote buy branch. The compact target CPI omits the fee PDA;
// prediction still requires its canonical immutable pre-Entry account cohort.
fn axiom_buy(a: &[Address], d: &[u8]) -> Result<TargetIntent, Reject> {
    if d.len() != 23 || d[0] != 0 || d[17..] != [0, 2, 53, 0, 50, 0] {
        return Err(Reject::Instruction);
    }
    if a.len() != 32
        || [a[4], a[23], a[26], a[28], a[29], a[30], a[31]] != [address(AXIOM); 7]
        || a[5] != pump::program_id()
        || a[22] != pump::program_id()
        || a[0] != a[12]
        || a[25] != a[0]
        || a[1] != a[7]
        || a[10] != wsol()
        || !supported_token(a[15])
        || a[16] != token::legacy_program_id()
        || a[24] != token::legacy_program_id()
        || a[3] != system()
        || a[17] != system()
        || read(d, 9)? == 0
    {
        return Err(Reject::Accounts);
    }
    let mut projection = vec![Address::default(); 23];
    projection[0] = a[6];
    projection[1] = a[12];
    projection[2] = a[8];
    projection[3] = a[9];
    projection[4] = a[10];
    projection[5] = a[11];
    projection[6] = a[7];
    projection[7] = a[13];
    projection[8] = a[14];
    projection[11] = a[15];
    projection[12] = a[16];
    projection[21] = Address::new(
        Pubkey::find_program_address(
            &[b"fee_config", &pump::program_id().to_bytes()],
            &Pubkey::new_from_array(fee_program().to_bytes()),
        )
        .0
        .to_bytes(),
    );
    projection[22] = fee_program();
    // Fixed branch forwards the declared quote input and minimum base output1.
    // Wrapper reference checks and whole-transaction success remain unproven.
    pump_projection(
        projection,
        read(d, 1)?,
        1,
        true,
        RouterProfile::AxiomPumpBuy,
    )
}

fn compact_jupiter(a: &[Address], d: &[u8]) -> Result<TargetIntent, Reject> {
    let (amount, swap, kind) = plan(d).map_err(|_| Reject::Instruction)?;
    if kind != 2 || swap != 193 || d.get(35) != Some(&0) {
        return Err(Reject::UnsupportedProtocol);
    }
    if d.get(26..30) != Some(&[0, 0, 0, 0]) {
        return Err(Reject::Fee);
    }
    if a.len() != 30
        || a[3] != wsol()
        || a[4] == wsol()
        || a[5] != token::legacy_program_id()
        || !supported_token(a[6])
        || a[8] != address("D8cy77BBepLMngZx6ZukaTff5hCt1HrWyKk3Hnd9oitf")
        || [a[7], a[9], a[29]] != [super::program_id(); 3]
        || a[10] != pump::program_id()
        || a[27] != pump::program_id()
        || a[12] != a[0]
        || a[14] != a[4]
        || a[15] != a[3]
        || a[16] != a[2]
        || a[17] != a[1]
        || a[20] != a[6]
        || a[21] != a[5]
        || a[22] != system()
        || a[28] != a[0]
    {
        return Err(Reject::Accounts);
    }
    let mut projection = vec![Address::default(); 23];
    projection[..9].copy_from_slice(&a[11..20]);
    projection[11] = a[20];
    projection[12] = a[21];
    projection[21] = a[24];
    projection[22] = fee_program();
    let slippage = u16::from_le_bytes(d[24..26].try_into().map_err(|_| Reject::Instruction)?);
    let quoted = read(d, 16)?;
    let minimum = u64::try_from(u128::from(quoted) * u128::from(10_000 - slippage) / 10_000)
        .map_err(|_| Reject::Instruction)?;
    pump_projection(
        projection,
        amount,
        minimum.max(1),
        true,
        RouterProfile::JupiterPumpV2,
    )
}

fn pump_projection(
    a: Vec<Address>,
    amount: u64,
    minimum: u64,
    buy: bool,
    profile: RouterProfile,
) -> Result<TargetIntent, Reject> {
    let global = Pubkey::find_program_address(
        &[b"global_config"],
        &Pubkey::new_from_array(pump::program_id().to_bytes()),
    )
    .0;
    let fee = Pubkey::find_program_address(
        &[b"fee_config", &pump::program_id().to_bytes()],
        &Pubkey::new_from_array(fee_program().to_bytes()),
    )
    .0;
    if amount == 0
        || a[2].to_bytes() != global.to_bytes()
        || a[if buy { 21 } else { 19 }].to_bytes() != fee.to_bytes()
    {
        return Err(Reject::Accounts);
    }
    let descriptor = PoolIntent {
        pool: a[0],
        venue: TriggerVenue::Pump,
        mints: [a[3], a[4]],
        vaults: [a[7], a[8]],
        programs: [a[11], a[12]],
        input_index: usize::from(buy),
        amount,
        amount_is_output: false,
    };
    let impact = SwapIntent::attributed_exact_in(
        pump::program_id(),
        a,
        if buy { PUMP_BUY_EXACT_QUOTE } else { PUMP_SELL },
        amount,
        minimum,
        None,
    );
    Ok(TargetIntent::Routed(Box::new(RoutedIntent(
        descriptor,
        Some(impact),
        Some(profile),
    ))))
}

fn read(d: &[u8], at: usize) -> Result<u64, Reject> {
    Ok(u64::from_le_bytes(
        d.get(at..at + 8)
            .ok_or(Reject::Instruction)?
            .try_into()
            .map_err(|_| Reject::Instruction)?,
    ))
}
fn supported_token(a: Address) -> bool {
    a == token::legacy_program_id() || a == token::token_2022_program_id()
}
fn fee_program() -> Address {
    address("pfeeUxB6jkeY1Hxd7CsFCAjcbHA9rWtchMGdZ6VojVZ")
}
fn system() -> Address {
    address("11111111111111111111111111111111")
}
fn address(s: &str) -> Address {
    s.parse().expect("pinned protocol address")
}

// V2 BuyEvent reports the curve quote, whereas the existing exact-quote input
// estimator reports the fee-inclusive input. Normalize ONLY this new profile's
// observation; leave all existing direct/router results and movement math intact.
pub(crate) fn normalize_buy_quote(
    mut prediction: PredictedImpact,
    accounts: &[AccountSnapshot],
    input: u64,
) -> Result<PredictedImpact, ImpactError> {
    let ImpactMovement::Pump {
        pre_base,
        pre_quote,
        virtual_quote,
        base_amount,
        ..
    } = prediction.movement
    else {
        return Err(ImpactError::Unsupported);
    };
    let get = |address| {
        accounts
            .iter()
            .find(|a| a.address == address)
            .ok_or(ImpactError::State)
    };
    let pool_account = get(prediction.pool)?;
    let pool = pump::parse_pool(pool_account).map_err(|_| ImpactError::State)?;
    let dependencies = crate::impact::pump_prediction_dependencies(&pool);
    let global =
        pump::parse_global_config(get(dependencies[4])?).map_err(|_| ImpactError::State)?;
    let state = layout::parse_pump_pool(&pool_account.data)?;
    let canonical = Pubkey::find_program_address(
        &[b"pool-authority", &pool.base_mint.to_bytes()],
        &"6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P"
            .parse()
            .map_err(|_| ImpactError::State)?,
    )
    .0;
    let mut fees = layout::select_pump_fees_from_data(
        &get(dependencies[5])?.data,
        layout::PumpFees {
            lp_fee_bps: global.fees.lp_fee_bps,
            protocol_fee_bps: global.fees.protocol_fee_bps,
            creator_fee_bps: global.fees.creator_fee_bps,
        },
        state.creator == canonical.to_bytes(),
        layout::mint_supply(&get(pool.base_mint)?.data)?,
        pre_base,
        pre_quote
            .checked_add(virtual_quote)
            .ok_or(ImpactError::Arithmetic)?,
    )?;
    if pool.coin_creator == Address::default() {
        fees.creator_fee_bps = 0;
    }
    let quote = math::pump_buy_exact_quote_in(
        input,
        pre_base,
        pre_quote,
        virtual_quote,
        fees.lp_fee_bps,
        fees.protocol_fee_bps,
        fees.creator_fee_bps,
    )?;
    if quote.amount_out != base_amount {
        return Err(ImpactError::State);
    }
    prediction.quote_lamports = input
        .checked_sub(quote.fee)
        .ok_or(ImpactError::Arithmetic)?;
    Ok(prediction)
}
