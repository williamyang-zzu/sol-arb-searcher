//! Full pinned `RouteV2` syntax and bounded logical-token graph.
//! No CPI, account scan, RPC, fee inference or activation permission here.
pub mod binding;
pub mod schema;
use schema::Swap;

pub const MAX_STEPS: usize = 16;
pub const MAX_TOKEN_SLOTS: usize = 32;
const MAX_DATA: usize = 4096;
const MAX_VECTOR: usize = 32;
const MAX_ELEMENTS: usize = 256;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Instruction,
    Truncated,
    Trailing,
    Budget,
    UnknownVariant,
    Boolean,
    Graph,
}
impl Error {
    #[must_use]
    pub const fn stage(self) -> &'static str {
        match self {
            Self::Instruction => "route-instruction-unsupported",
            Self::Truncated | Self::Trailing | Self::Boolean => "route-plan-malformed",
            Self::Budget => "route-plan-budget",
            Self::UnknownVariant => "route-plan-unknown-variant",
            Self::Graph => "route-graph-unsupported",
        }
    }
}

pub(super) struct Reader<'a> {
    data: &'a [u8],
    remaining_elements: usize,
}
impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let bytes = self.data.get(..N).ok_or(Error::Truncated)?;
        let result = bytes.try_into().map_err(|_| Error::Truncated)?;
        self.data = &self.data[N..];
        Ok(result)
    }
}
pub(super) trait Decode: Sized {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error>;
}
macro_rules! number {
    ($($t:ty),*) => {$ (
        impl Decode for $t {
            fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
                Ok(Self::from_le_bytes(r.take()?))
            }
        }
    )*};
}
number!(u8, u16, u32, u64, u128);
impl Decode for bool {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        match u8::decode(r)? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Error::Boolean),
        }
    }
}
impl<T: Decode> Decode for Option<T> {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        if bool::decode(r)? {
            Ok(Some(T::decode(r)?))
        } else {
            Ok(None)
        }
    }
}
impl<T: Decode> Decode for Vec<T> {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        let count = usize::try_from(u32::decode(r)?).map_err(|_| Error::Budget)?;
        if count > MAX_VECTOR || count > r.remaining_elements {
            return Err(Error::Budget);
        }
        r.remaining_elements -= count;
        // Validate length before allocation, including nested candidate vectors.
        (0..count).map(|_| T::decode(r)).collect()
    }
}
impl<T: Decode, const N: usize> Decode for [T; N] {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        let mut items = Vec::with_capacity(N);
        for _ in 0..N {
            items.push(T::decode(r)?);
        }
        items.try_into().map_err(|_| Error::Budget)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Step {
    pub swap: Swap,
    pub bps: u16,
    /// Logical token register, NOT a transaction account index.
    pub input: u8,
    pub output: u8,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Plan {
    pub in_amount: u64,
    pub quoted_out_amount: u64,
    pub slippage_bps: u16,
    pub platform_fee_bps: u16,
    pub positive_slippage_bps: u16,
    pub steps: Vec<Step>,
}
impl Plan {
    /// Decode every byte using the pinned enum layout. Unknown tags cannot be skipped.
    /// Syntax success alone does not authorize binding, quotes or early activation.
    /// # Errors
    /// Unknown tags, invalid Boolean/option values, truncation, trailing bytes and
    /// finite byte/step/vector budgets fail closed before unbounded allocation.
    pub fn decode(data: &[u8]) -> Result<Self, Error> {
        if data.len() > MAX_DATA {
            return Err(Error::Budget);
        }
        if data.get(..8) != Some(&super::ROUTE_V2) {
            return Err(Error::Instruction);
        }
        let mut r = Reader {
            data: &data[8..],
            remaining_elements: MAX_ELEMENTS,
        };
        let in_amount = u64::decode(&mut r)?;
        let quoted_out_amount = u64::decode(&mut r)?;
        let slippage_bps = u16::decode(&mut r)?;
        let platform_fee_bps = u16::decode(&mut r)?;
        let positive_slippage_bps = u16::decode(&mut r)?;
        let count = usize::try_from(u32::decode(&mut r)?).map_err(|_| Error::Budget)?;
        if count == 0 || count > MAX_STEPS {
            return Err(Error::Budget);
        }
        let mut steps = Vec::with_capacity(count);
        for _ in 0..count {
            steps.push(Step {
                swap: Swap::decode(&mut r)?,
                bps: u16::decode(&mut r)?,
                input: u8::decode(&mut r)?,
                output: u8::decode(&mut r)?,
            });
        }
        if !r.data.is_empty() {
            return Err(Error::Trailing);
        }
        Ok(Self {
            in_amount,
            quoted_out_amount,
            slippage_bps,
            platform_fee_bps,
            positive_slippage_bps,
            steps,
        })
    }

    /// Interpret a finite DAG whose root is logical register0. A register must
    /// be fully produced before consumption; weights allocate its entire input.
    /// # Errors
    /// Cycles, forward references, disconnected outputs, invalid allocation or
    /// unsupported register/step budgets are distinct from malformed syntax.
    pub fn graph(&self) -> Result<Graph, Error> {
        if self.steps.is_empty() || self.steps.len() > MAX_STEPS {
            return Err(Error::Graph);
        }
        let mut producers = vec![Vec::new(); MAX_TOKEN_SLOTS];
        let mut consumers = vec![Vec::new(); MAX_TOKEN_SLOTS];
        let mut weights = [0u32; MAX_TOKEN_SLOTS];
        for (i, step) in self.steps.iter().enumerate() {
            let (input, output) = (usize::from(step.input), usize::from(step.output));
            if input >= MAX_TOKEN_SLOTS
                || output >= MAX_TOKEN_SLOTS
                || input == output
                || output == 0
                || !(1..=10_000).contains(&step.bps)
            {
                return Err(Error::Graph);
            }
            producers[output].push(i);
            consumers[input].push(i);
            weights[input] += u32::from(step.bps);
        }
        let mut terminal = None;
        for slot in 0..MAX_TOKEN_SLOTS {
            if !consumers[slot].is_empty() {
                if weights[slot] != 10_000 || (slot != 0 && producers[slot].is_empty()) {
                    return Err(Error::Graph);
                }
                if producers[slot].iter().any(|p| *p >= consumers[slot][0]) {
                    return Err(Error::Graph);
                }
            } else if !producers[slot].is_empty() && terminal.replace(slot).is_some() {
                return Err(Error::Graph);
            }
        }
        if consumers[0].is_empty() {
            return Err(Error::Graph);
        }
        Ok(Graph {
            producers,
            terminal: terminal.ok_or(Error::Graph)?,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Graph {
    producers: Vec<Vec<usize>>,
    pub terminal: usize,
}
impl Graph {
    /// Minimal ordered dependency closure, including the selected step. This is
    /// a plan, not evidence that any DEX/account/input amount is supported.
    /// # Errors
    /// The selected step must belong to the same validated plan.
    pub fn dependency_closure(&self, plan: &Plan, selected: usize) -> Result<Vec<usize>, Error> {
        if selected >= plan.steps.len() || plan.graph()? != *self {
            return Err(Error::Graph);
        }
        let mut required = [false; MAX_STEPS];
        required[selected] = true;
        for i in (0..=selected).rev() {
            if required[i] {
                for predecessor in &self.producers[usize::from(plan.steps[i].input)] {
                    required[*predecessor] = true;
                }
            }
        }
        Ok((0..=selected).filter(|i| required[*i]).collect())
    }
}

#[cfg(test)]
mod tests;

/// Cheap bounded pre-ALT eligibility for known target DEX syntax. This is not
/// account binding or early permission; routes without a target DEX cannot
/// generate whole-chain lookup hydration.
#[must_use]
pub fn candidate(data: &[u8]) -> bool {
    Plan::decode(data).is_ok_and(|p| {
        p.graph().is_ok()
            && p.in_amount > 0
            && p.slippage_bps <= 10_000
            && (1..10_000).contains(&p.platform_fee_bps)
            && p.positive_slippage_bps == 0
            && (2..=3).contains(&p.steps.len())
            && p.steps.iter().all(|s| {
                s.input == 0
                    && s.output == p.steps[0].output
                    && match &s.swap {
                        Swap::PumpSwapBuyV4 { .. } => true,
                        Swap::MeteoraDlmmSwapV2 {
                            remaining_accounts_info,
                        } => remaining_accounts_info.slices.is_empty(),
                        _ => false,
                    }
            })
            && p.steps
                .iter()
                .filter(|s| matches!(s.swap, Swap::PumpSwapBuyV4 { .. }))
                .count()
                == 1
    })
}

/// Classify observed syntax without causing ALT repair for unsupported shapes.
#[must_use]
pub fn prebinding_stage(data: &[u8]) -> &'static str {
    match Plan::decode(data) {
        Err(error) => error.stage(),
        Ok(plan) => match plan.graph() {
            Err(error) => error.stage(),
            Ok(_) => {
                if plan.steps.iter().any(|s| !match &s.swap {
                    Swap::PumpSwapBuyV4 { .. } | Swap::PumpSwapSellV4 { .. } => true,
                    Swap::MeteoraDlmmSwapV2 {
                        remaining_accounts_info,
                    } => remaining_accounts_info.slices.is_empty(),
                    _ => false,
                }) {
                    "route-account-binding-unsupported"
                } else {
                    "route-dependency-unsupported"
                }
            }
        },
    }
}
