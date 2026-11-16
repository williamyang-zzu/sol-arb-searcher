//! Pinned OKX outer syntax and explicit predecessor amount dependencies.
//! Parsing a plan is not a quote, account-state proof or activation permission.
pub mod binding;
pub mod schema;
use schema::{Dex, DynamicCandidate, SelectionMode, SwapArgs};

pub const SWAP_TOB: [u8; 8] = [170, 41, 85, 177, 132, 80, 31, 53];
const MAX_DATA: usize = 4096;
const MAX_VECTOR: usize = 16;
const MAX_ELEMENTS: usize = 128;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Instruction,
    Truncated,
    Trailing,
    Budget,
    UnknownVariant,
    Boolean,
    Graph,
    Accounts,
    Fee,
    MissingOutput,
    Arithmetic,
}
impl Error {
    #[must_use]
    pub const fn stage(self) -> &'static str {
        match self {
            Self::Instruction => "route-instruction-unsupported",
            Self::Truncated | Self::Trailing | Self::Boolean => "route-plan-malformed",
            Self::Budget => "route-plan-budget",
            Self::UnknownVariant => "route-plan-unknown-variant",
            Self::Graph => "route-dependency-unsupported",
            Self::Accounts => "route-account-layout",
            Self::Fee => "route-fee-unsupported",
            Self::MissingOutput => "route-upstream-quote-unavailable",
            Self::Arithmetic => "route-amount-arithmetic",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Plan {
    pub args: SwapArgs,
    /// Kept verbatim. Its packed flags are not inferred from an apparent bps value.
    pub commission_info: u32,
    pub platform_fee_rate: u16,
    pub trim_rate: u8,
}
impl Plan {
    /// Decode complete official Borsh syntax before interpreting a supported graph.
    /// # Errors
    /// Unknown variants, malformed bytes and finite vector/byte budgets fail closed.
    pub fn decode(data: &[u8]) -> Result<Self, Error> {
        if data.len() > MAX_DATA {
            return Err(Error::Budget);
        }
        if data.get(..8) != Some(&SWAP_TOB) {
            return Err(Error::Instruction);
        }
        let mut r = Reader {
            data: &data[8..],
            remaining_elements: MAX_ELEMENTS,
        };
        let args = SwapArgs::decode(&mut r)?;
        let commission_info = u32::decode(&mut r)?;
        let platform_fee_rate = u16::decode(&mut r)?;
        let trim_rate = u8::decode(&mut r)?;
        if !r.data.is_empty() {
            return Err(Error::Trailing);
        }
        if args.routes.is_empty() {
            return Err(Error::Graph);
        }
        Ok(Self {
            args,
            commission_info,
            platform_fee_rate,
            trim_rate,
        })
    }

    /// Recognize only the evidenced dynamic USDC/WSOL -> parallel buy topology.
    /// `Route.index` remains a routing byte, never a transaction-account index.
    /// # Errors
    /// Other graph/fee semantics must be evidenced independently, not guessed.
    pub fn predecessor_buy(&self) -> Result<Dependencies, Error> {
        let [upstream, pump, dlmm] = self.args.routes.as_slice() else {
            return Err(Error::Graph);
        };
        let Dex::DynamicRouteV1(spec) = &upstream.dex else {
            return Err(Error::Graph);
        };
        if !matches!(
            spec.candidates.as_slice(),
            [
                DynamicCandidate::Kipseli,
                DynamicCandidate::ZerofiWithSig { .. }
            ]
        ) || spec.mode != SelectionMode::Auto
            || upstream.weight != 10_000
            || upstream.index != 1
            || pump.dex != Dex::PumpswapBuyV2
            || dlmm.dex != Dex::MeteoraDlmmSwap2
            || pump.index != 0x12
            || dlmm.index != 0x12
            || pump.weight == 0
            || dlmm.weight == 0
            || u32::from(pump.weight) + u32::from(dlmm.weight) != 10_000
            || self.args.amount_in == 0
            || self.args.expect_amount_out == 0
            || self.args.slippage > 10_000
        {
            return Err(Error::Graph);
        }
        // Exactly the fixed-SBF reviewed input commission. No general fee decoder.
        if self.commission_info != 0x800c_3500 || self.platform_fee_rate != 0 || self.trim_rate != 0
        {
            return Err(Error::Fee);
        }
        Ok(Dependencies {
            input: self.args.amount_in,
            pump_bps: pump.weight,
        })
    }
}

/// The first amount is declared; both child inputs depend on the upstream output.
/// This value cannot manufacture an upstream quote or an executable `TargetIntent`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Dependencies {
    input: u64,
    pump_bps: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AmountDependency {
    Declared(u64),
    UpstreamShare { predecessor: usize, bps: u16 },
    UpstreamRemainder { predecessor: usize, after: usize },
}
impl Dependencies {
    #[must_use]
    pub const fn inputs(self) -> [AmountDependency; 3] {
        [
            AmountDependency::Declared(self.input),
            AmountDependency::UpstreamShare {
                predecessor: 0,
                bps: self.pump_bps,
            },
            AmountDependency::UpstreamRemainder {
                predecessor: 0,
                after: 1,
            },
        ]
    }

    /// Pure allocation after a separately proven upstream output. No quote fallback.
    /// The final child receives the remainder, preserving every raw unit.
    /// # Errors
    /// Missing/zero output or a rounded-to-zero branch remains unavailable.
    pub fn allocate(self, upstream_output: Option<u64>) -> Result<[u64; 3], Error> {
        let total = upstream_output
            .filter(|v| *v > 0)
            .ok_or(Error::MissingOutput)?;
        let pump = u64::try_from(u128::from(total) * u128::from(self.pump_bps) / 10_000)
            .map_err(|_| Error::Arithmetic)?;
        let dlmm = total.checked_sub(pump).ok_or(Error::Arithmetic)?;
        if pump == 0 || dlmm == 0 {
            return Err(Error::Arithmetic);
        }
        Ok([self.input, pump, dlmm])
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
number!(u8, u16, u32, u64, u128, i64);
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

#[cfg(test)]
mod tests;
