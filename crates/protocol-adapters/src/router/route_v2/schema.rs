//! GENERATED from the hash-pinned on-chain IDL by tests/router-branches/generate-jupiter-schema.py.
//! Typed syntax only: a decoded enum does not establish account binding or prediction support.
#![allow(clippy::enum_variant_names, clippy::too_many_lines)]
use super::{Decode, Error, Reader};
pub const IDL_SHA256: &str = "11e04af55c8b102ac4230b55cb77df7ab1ce30295f18e5cdb2432d8279e7b981";
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BisonFiPredictSide {
    Yes,
    No,
}
impl Decode for BisonFiPredictSide {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        match u8::decode(r)? {
            0 => Ok(Self::Yes),
            1 => Ok(Self::No),
            _ => Err(Error::UnknownVariant),
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CandidateSwap {
    HumidiFi {
        swap_id: u64,
        is_base_to_quote: bool,
    },
    TesseraV {
        side: Side,
    },
    HumidiFiV2 {
        swap_id: u64,
        is_base_to_quote: bool,
    },
    RaydiumV2,
    RaydiumClmm,
    Whirlpool {
        a_to_b: bool,
    },
    ZeroFi,
    BisonFiV2 {
        a_to_b: bool,
    },
    GoonFiV2 {
        is_bid: bool,
    },
    GoonFiV3 {
        is_bid: bool,
    },
    WhirlpoolV2 {
        a_to_b: bool,
        remaining_accounts_info: Option<RemainingAccountsInfo>,
    },
    ZeroFiSwapV2,
    BisonFiMarketBacked {
        a_to_b: bool,
    },
    RaydiumClmmV2,
    TesseraVV2 {
        side: Side,
    },
    HumidiFiRouter {
        claimed_ms: u64,
        seed_rng: [u8; 32],
        token: [u8; 16],
        is_base_to_quote: bool,
    },
    HumidiFiRouterV2 {
        router_id: u64,
        claimed_ms: u64,
        seed_rng: [u8; 32],
        token: [u8; 16],
        is_base_to_quote: bool,
    },
    HumidiFiRouterV3 {
        router_id: u64,
        generation: u64,
        minted: u64,
        expiry: u64,
        seed_rng: [u8; 32],
        token: [u8; 16],
        is_base_to_quote: bool,
    },
    ZeroFiSwapV3,
    BisonFiMarketBackedV2 {
        a_to_b: bool,
    },
    GoonFiV4 {
        is_bid: bool,
    },
    BisonFiMarketBackedV3 {
        a_to_b: bool,
    },
    TesseraVV3 {
        side: Side,
    },
}
impl Decode for CandidateSwap {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        match u8::decode(r)? {
            0 => Ok(Self::HumidiFi {
                swap_id: Decode::decode(r)?,
                is_base_to_quote: Decode::decode(r)?,
            }),
            1 => Ok(Self::TesseraV {
                side: Decode::decode(r)?,
            }),
            2 => Ok(Self::HumidiFiV2 {
                swap_id: Decode::decode(r)?,
                is_base_to_quote: Decode::decode(r)?,
            }),
            3 => Ok(Self::RaydiumV2),
            4 => Ok(Self::RaydiumClmm),
            5 => Ok(Self::Whirlpool {
                a_to_b: Decode::decode(r)?,
            }),
            6 => Ok(Self::ZeroFi),
            7 => Ok(Self::BisonFiV2 {
                a_to_b: Decode::decode(r)?,
            }),
            8 => Ok(Self::GoonFiV2 {
                is_bid: Decode::decode(r)?,
            }),
            9 => Ok(Self::GoonFiV3 {
                is_bid: Decode::decode(r)?,
            }),
            10 => Ok(Self::WhirlpoolV2 {
                a_to_b: Decode::decode(r)?,
                remaining_accounts_info: Decode::decode(r)?,
            }),
            11 => Ok(Self::ZeroFiSwapV2),
            12 => Ok(Self::BisonFiMarketBacked {
                a_to_b: Decode::decode(r)?,
            }),
            13 => Ok(Self::RaydiumClmmV2),
            14 => Ok(Self::TesseraVV2 {
                side: Decode::decode(r)?,
            }),
            15 => Ok(Self::HumidiFiRouter {
                claimed_ms: Decode::decode(r)?,
                seed_rng: Decode::decode(r)?,
                token: Decode::decode(r)?,
                is_base_to_quote: Decode::decode(r)?,
            }),
            16 => Ok(Self::HumidiFiRouterV2 {
                router_id: Decode::decode(r)?,
                claimed_ms: Decode::decode(r)?,
                seed_rng: Decode::decode(r)?,
                token: Decode::decode(r)?,
                is_base_to_quote: Decode::decode(r)?,
            }),
            17 => Ok(Self::HumidiFiRouterV3 {
                router_id: Decode::decode(r)?,
                generation: Decode::decode(r)?,
                minted: Decode::decode(r)?,
                expiry: Decode::decode(r)?,
                seed_rng: Decode::decode(r)?,
                token: Decode::decode(r)?,
                is_base_to_quote: Decode::decode(r)?,
            }),
            18 => Ok(Self::ZeroFiSwapV3),
            19 => Ok(Self::BisonFiMarketBackedV2 {
                a_to_b: Decode::decode(r)?,
            }),
            20 => Ok(Self::GoonFiV4 {
                is_bid: Decode::decode(r)?,
            }),
            21 => Ok(Self::BisonFiMarketBackedV3 {
                a_to_b: Decode::decode(r)?,
            }),
            22 => Ok(Self::TesseraVV3 {
                side: Decode::decode(r)?,
            }),
            _ => Err(Error::UnknownVariant),
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CandidateSwapWithBps {
    pub candidate_swap: CandidateSwap,
    pub bps: u32,
}
impl Decode for CandidateSwapWithBps {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Self {
            candidate_swap: Decode::decode(r)?,
            bps: Decode::decode(r)?,
        })
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HyloSwapType {
    MintStable,
    RedeemStable,
    MintLever,
    RedeemLever,
    SwapStableToLever,
    SwapLeverToStable,
    StabilityPoolDeposit,
    StabilityPoolWithdraw,
}
impl Decode for HyloSwapType {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        match u8::decode(r)? {
            0 => Ok(Self::MintStable),
            1 => Ok(Self::RedeemStable),
            2 => Ok(Self::MintLever),
            3 => Ok(Self::RedeemLever),
            4 => Ok(Self::SwapStableToLever),
            5 => Ok(Self::SwapLeverToStable),
            6 => Ok(Self::StabilityPoolDeposit),
            7 => Ok(Self::StabilityPoolWithdraw),
            _ => Err(Error::UnknownVariant),
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PerenaTrancheKind {
    Junior,
    Senior,
}
impl Decode for PerenaTrancheKind {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        match u8::decode(r)? {
            0 => Ok(Self::Junior),
            1 => Ok(Self::Senior),
            _ => Err(Error::UnknownVariant),
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RemainingAccountsInfo {
    pub slices: Vec<RemainingAccountsSlice>,
}
impl Decode for RemainingAccountsInfo {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Self {
            slices: Decode::decode(r)?,
        })
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RemainingAccountsSlice {
    pub accounts_type: u8,
    pub length: u8,
}
impl Decode for RemainingAccountsSlice {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Self {
            accounts_type: Decode::decode(r)?,
            length: Decode::decode(r)?,
        })
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SanctumSolsSwapType {
    Mint,
    Claim,
    ClaimHolding,
}
impl Decode for SanctumSolsSwapType {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        match u8::decode(r)? {
            0 => Ok(Self::Mint),
            1 => Ok(Self::Claim),
            2 => Ok(Self::ClaimHolding),
            _ => Err(Error::UnknownVariant),
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Side {
    Bid,
    Ask,
}
impl Decode for Side {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        match u8::decode(r)? {
            0 => Ok(Self::Bid),
            1 => Ok(Self::Ask),
            _ => Err(Error::UnknownVariant),
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Swap {
    Saber,
    SaberAddDecimalsDeposit,
    SaberAddDecimalsWithdraw,
    TokenSwap,
    Sencha,
    Step,
    Cropper,
    Raydium,
    Crema {
        a_to_b: bool,
    },
    Lifinity,
    Mercurial,
    Cykura,
    Serum {
        side: Side,
    },
    MarinadeDeposit,
    MarinadeUnstake,
    Aldrin {
        side: Side,
    },
    AldrinV2 {
        side: Side,
    },
    Whirlpool {
        a_to_b: bool,
    },
    Invariant {
        x_to_y: bool,
    },
    Meteora,
    GooseFX,
    DeltaFi {
        stable: bool,
    },
    Balansol,
    MarcoPolo {
        x_to_y: bool,
    },
    Dradex {
        side: Side,
    },
    LifinityV2,
    RaydiumClmm,
    Openbook {
        side: Side,
    },
    Phoenix {
        side: Side,
    },
    Symmetry {
        from_token_id: u64,
        to_token_id: u64,
    },
    TokenSwapV2,
    HeliumTreasuryManagementRedeemV0,
    StakeDexStakeWrappedSol,
    StakeDexSwapViaStake {
        bridge_stake_seed: u32,
    },
    GooseFXV2,
    Perps,
    PerpsAddLiquidity,
    PerpsRemoveLiquidity,
    MeteoraDlmm,
    OpenBookV2 {
        side: Side,
    },
    RaydiumClmmV2,
    StakeDexPrefundWithdrawStakeAndDepositStake {
        bridge_stake_seed: u32,
    },
    Clone {
        pool_index: u8,
        quantity_is_input: bool,
        quantity_is_collateral: bool,
    },
    SanctumS {
        src_lst_value_calc_accs: u8,
        dst_lst_value_calc_accs: u8,
        src_lst_index: u32,
        dst_lst_index: u32,
    },
    SanctumSAddLiquidity {
        lst_value_calc_accs: u8,
        lst_index: u32,
    },
    SanctumSRemoveLiquidity {
        lst_value_calc_accs: u8,
        lst_index: u32,
    },
    RaydiumCP,
    WhirlpoolSwapV2 {
        a_to_b: bool,
        remaining_accounts_info: Option<RemainingAccountsInfo>,
    },
    OneIntro,
    PumpWrappedBuy,
    PumpWrappedSell,
    PerpsV2,
    PerpsV2AddLiquidity,
    PerpsV2RemoveLiquidity,
    MoonshotWrappedBuy,
    MoonshotWrappedSell,
    StabbleStableSwap,
    StabbleWeightedSwap,
    Obric {
        x_to_y: bool,
    },
    FoxBuyFromEstimatedCost,
    FoxClaimPartial {
        is_y: bool,
    },
    SolFi {
        is_quote_to_base: bool,
    },
    SolayerDelegateNoInit,
    SolayerUndelegateNoInit,
    TokenMill {
        side: Side,
    },
    DaosFunBuy,
    DaosFunSell,
    ZeroFi,
    StakeDexWithdrawWrappedSol,
    VirtualsBuy,
    VirtualsSell,
    Perena {
        in_index: u8,
        out_index: u8,
    },
    PumpSwapBuy,
    PumpSwapSell,
    Gamma,
    MeteoraDlmmSwapV2 {
        remaining_accounts_info: RemainingAccountsInfo,
    },
    Woofi,
    MeteoraDammV2,
    MeteoraDynamicBondingCurveSwap,
    StabbleStableSwapV2,
    StabbleWeightedSwapV2,
    RaydiumLaunchlabBuy {
        share_fee_rate: u64,
    },
    RaydiumLaunchlabSell {
        share_fee_rate: u64,
    },
    BoopdotfunWrappedBuy,
    BoopdotfunWrappedSell,
    Plasma {
        side: Side,
    },
    GoonFi {
        is_bid: bool,
        blacklist_bump: u8,
    },
    HumidiFi {
        swap_id: u64,
        is_base_to_quote: bool,
    },
    MeteoraDynamicBondingCurveSwapWithRemainingAccounts,
    TesseraV {
        side: Side,
    },
    PumpWrappedBuyV2,
    PumpWrappedSellV2,
    PumpSwapBuyV2,
    PumpSwapSellV2,
    Heaven {
        a_to_b: bool,
    },
    SolFiV2 {
        is_quote_to_base: bool,
    },
    Aquifer,
    PumpWrappedBuyV3,
    PumpWrappedSellV3,
    PumpSwapBuyV3,
    PumpSwapSellV3,
    JupiterLendDeposit,
    JupiterLendRedeem,
    DefiTuna {
        a_to_b: bool,
        remaining_accounts_info: Option<RemainingAccountsInfo>,
    },
    AlphaQ {
        a_to_b: bool,
    },
    RaydiumV2,
    SarosDlmm {
        swap_for_y: bool,
    },
    Futarchy {
        side: Side,
    },
    MeteoraDammV2WithRemainingAccounts,
    Obsidian,
    WhaleStreet {
        side: Side,
    },
    DynamicV1 {
        candidate_swaps: Vec<CandidateSwap>,
        best_position: Option<u8>,
    },
    PumpWrappedBuyV4,
    PumpWrappedSellV4,
    CarrotIssue,
    CarrotRedeem,
    Manifest {
        side: Side,
    },
    BisonFi {
        a_to_b: bool,
    },
    HumidiFiV2 {
        swap_id: u64,
        is_base_to_quote: bool,
    },
    PerenaStar {
        is_mint: bool,
    },
    JupiterRfqV2 {
        side: Side,
        fill_data: Vec<u8>,
    },
    GoonFiV2 {
        is_bid: bool,
    },
    Scorch {
        swap_id: u128,
    },
    VaultLiquidUnstake {
        lst_amounts: [u64; 5],
        seed: u64,
    },
    XOrca,
    Quantum {
        side: Side,
    },
    WhaleStreetV2 {
        side: Side,
        auth_amount_in: u64,
        auth: u64,
    },
    Riptide {
        amount_is_token_a: bool,
    },
    RunnerRodeo,
    TaurusFi {
        is_base_in: bool,
    },
    Omnipair,
    MSwap,
    Hylo {
        swap_type: HyloSwapType,
    },
    VoltrDeposit,
    VoltrWithdraw,
    SanctumSV2 {
        src_lst_value_calc_accs: u8,
        dst_lst_value_calc_accs: u8,
        src_lst_index: u32,
        dst_lst_index: u32,
    },
    LemmingsFi {
        is_base_in: bool,
    },
    ScaleVmmBuy,
    ScaleVmmSell,
    ScaleAmmBuy,
    ScaleAmmSell,
    BisonFiV2 {
        a_to_b: bool,
    },
    Trends,
    HumaDeposit,
    HumaInstantWithdraw,
    Kipseli {
        is_base_to_quote: bool,
    },
    DynamicV2 {
        candidate_swaps: Vec<CandidateSwapWithBps>,
        max_split_quote_calls: u8,
        max_split_candidates: u8,
    },
    PumpSwapBuyV3WithCashbackClaim,
    PumpSwapSellV3WithCashbackClaim,
    PumpWrappedBuyV4WithCashbackClaim,
    PumpWrappedSellV4WithCashbackClaim,
    GoonFiV3 {
        is_bid: bool,
    },
    PumpWrappedBuyV5 {
        claim_cashback: bool,
    },
    PumpWrappedSellV5 {
        claim_cashback: bool,
    },
    ZeroFiSwapV2,
    BisonFiPredict {
        side: BisonFiPredictSide,
        is_buy: bool,
    },
    ByrealDynamicV3,
    Flux {
        swap_id: u64,
        base_to_quote: bool,
    },
    VaultLiquidSellLst,
    VaultLiquidBuyLst {
        lst_amount: u64,
    },
    KipseliV2 {
        is_base_to_quote: bool,
    },
    Deriverse {
        side: Side,
        instr_id: u32,
    },
    Hadron {
        is_x: bool,
    },
    BinaryFi,
    Metric {
        zero_for_one: bool,
    },
    JupiterLendDexSwap {
        swap0to1: bool,
    },
    Gatorswap {
        base_to_quote: bool,
    },
    Flint {
        is_global: bool,
        taker_buy: bool,
    },
    Denali {
        base_to_quote: bool,
    },
    PerenaStarV2Deposit,
    PerenaStarV2WithdrawFromExternal {
        external_liquidity_source: u8,
    },
    SanctumSols {
        swap_type: SanctumSolsSwapType,
    },
    HyloV2 {
        swap_type: HyloSwapType,
    },
    SanctumPamm,
    Archer {
        side: Side,
    },
    TrenchWrappedBuy,
    TrenchWrappedSell,
    BisonFiMarketBacked {
        a_to_b: bool,
    },
    TesseraVV2 {
        side: Side,
    },
    Stableswap,
    BinaryFiV2,
    KipseliV3 {
        is_base_to_quote: bool,
    },
    PerenaStarV2TrancheDeposit {
        kind: PerenaTrancheKind,
    },
    PerenaStarV2TrancheWithdrawFromExternal {
        kind: PerenaTrancheKind,
        external_liquidity_source: Option<u8>,
    },
    Quay {
        sell_base: bool,
    },
    HumidiFiRouter {
        claimed_ms: u64,
        seed_rng: [u8; 32],
        token: [u8; 16],
        is_base_to_quote: bool,
    },
    HumidiFiRouterV2 {
        router_id: u64,
        claimed_ms: u64,
        seed_rng: [u8; 32],
        token: [u8; 16],
        is_base_to_quote: bool,
    },
    PumpWrappedBuyV6 {
        claim_cashback: bool,
        allow_partial_fill: bool,
    },
    HyloRouter,
    Memefun {
        quote_to_base: bool,
    },
    HumidiFiRouterV3 {
        router_id: u64,
        generation: u64,
        minted: u64,
        expiry: u64,
        seed_rng: [u8; 32],
        token: [u8; 16],
        is_base_to_quote: bool,
    },
    PumpWrappedBuyV7 {
        allow_partial_fill: bool,
        close_user_volume_accumulator: bool,
    },
    PumpWrappedSellV6 {
        close_user_volume_accumulator: bool,
    },
    PumpSwapBuyV4 {
        close_user_volume_accumulator: bool,
    },
    PumpSwapSellV4 {
        close_user_volume_accumulator: bool,
    },
    ZeroFiSwapV3,
    DenaliV2 {
        base_to_quote: bool,
    },
    QuantumV2 {
        side: Side,
    },
    DrFraudsworthSolBuy,
    DrFraudsworthSolSell {
        is_zig: bool,
    },
    DrFraudsworthSplBuy,
    DrFraudsworthSplSell,
    DrFraudsworthVaultConvert,
    BisonFiMarketBackedV2 {
        a_to_b: bool,
    },
    GoonFiV4 {
        is_bid: bool,
    },
    BisonFiMarketBackedV3 {
        a_to_b: bool,
    },
    KipseliV4 {
        is_base_to_quote: bool,
    },
    ScorchV2 {
        swap_id: u128,
    },
    TesseraVV3 {
        side: Side,
    },
    QuantumV3 {
        side: Side,
    },
    MeteoraDlmmPro {
        remaining_accounts_info: RemainingAccountsInfo,
    },
}
impl Decode for Swap {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        match u8::decode(r)? {
            0 => Ok(Self::Saber),
            1 => Ok(Self::SaberAddDecimalsDeposit),
            2 => Ok(Self::SaberAddDecimalsWithdraw),
            3 => Ok(Self::TokenSwap),
            4 => Ok(Self::Sencha),
            5 => Ok(Self::Step),
            6 => Ok(Self::Cropper),
            7 => Ok(Self::Raydium),
            8 => Ok(Self::Crema {
                a_to_b: Decode::decode(r)?,
            }),
            9 => Ok(Self::Lifinity),
            10 => Ok(Self::Mercurial),
            11 => Ok(Self::Cykura),
            12 => Ok(Self::Serum {
                side: Decode::decode(r)?,
            }),
            13 => Ok(Self::MarinadeDeposit),
            14 => Ok(Self::MarinadeUnstake),
            15 => Ok(Self::Aldrin {
                side: Decode::decode(r)?,
            }),
            16 => Ok(Self::AldrinV2 {
                side: Decode::decode(r)?,
            }),
            17 => Ok(Self::Whirlpool {
                a_to_b: Decode::decode(r)?,
            }),
            18 => Ok(Self::Invariant {
                x_to_y: Decode::decode(r)?,
            }),
            19 => Ok(Self::Meteora),
            20 => Ok(Self::GooseFX),
            21 => Ok(Self::DeltaFi {
                stable: Decode::decode(r)?,
            }),
            22 => Ok(Self::Balansol),
            23 => Ok(Self::MarcoPolo {
                x_to_y: Decode::decode(r)?,
            }),
            24 => Ok(Self::Dradex {
                side: Decode::decode(r)?,
            }),
            25 => Ok(Self::LifinityV2),
            26 => Ok(Self::RaydiumClmm),
            27 => Ok(Self::Openbook {
                side: Decode::decode(r)?,
            }),
            28 => Ok(Self::Phoenix {
                side: Decode::decode(r)?,
            }),
            29 => Ok(Self::Symmetry {
                from_token_id: Decode::decode(r)?,
                to_token_id: Decode::decode(r)?,
            }),
            30 => Ok(Self::TokenSwapV2),
            31 => Ok(Self::HeliumTreasuryManagementRedeemV0),
            32 => Ok(Self::StakeDexStakeWrappedSol),
            33 => Ok(Self::StakeDexSwapViaStake {
                bridge_stake_seed: Decode::decode(r)?,
            }),
            34 => Ok(Self::GooseFXV2),
            35 => Ok(Self::Perps),
            36 => Ok(Self::PerpsAddLiquidity),
            37 => Ok(Self::PerpsRemoveLiquidity),
            38 => Ok(Self::MeteoraDlmm),
            39 => Ok(Self::OpenBookV2 {
                side: Decode::decode(r)?,
            }),
            40 => Ok(Self::RaydiumClmmV2),
            41 => Ok(Self::StakeDexPrefundWithdrawStakeAndDepositStake {
                bridge_stake_seed: Decode::decode(r)?,
            }),
            42 => Ok(Self::Clone {
                pool_index: Decode::decode(r)?,
                quantity_is_input: Decode::decode(r)?,
                quantity_is_collateral: Decode::decode(r)?,
            }),
            43 => Ok(Self::SanctumS {
                src_lst_value_calc_accs: Decode::decode(r)?,
                dst_lst_value_calc_accs: Decode::decode(r)?,
                src_lst_index: Decode::decode(r)?,
                dst_lst_index: Decode::decode(r)?,
            }),
            44 => Ok(Self::SanctumSAddLiquidity {
                lst_value_calc_accs: Decode::decode(r)?,
                lst_index: Decode::decode(r)?,
            }),
            45 => Ok(Self::SanctumSRemoveLiquidity {
                lst_value_calc_accs: Decode::decode(r)?,
                lst_index: Decode::decode(r)?,
            }),
            46 => Ok(Self::RaydiumCP),
            47 => Ok(Self::WhirlpoolSwapV2 {
                a_to_b: Decode::decode(r)?,
                remaining_accounts_info: Decode::decode(r)?,
            }),
            48 => Ok(Self::OneIntro),
            49 => Ok(Self::PumpWrappedBuy),
            50 => Ok(Self::PumpWrappedSell),
            51 => Ok(Self::PerpsV2),
            52 => Ok(Self::PerpsV2AddLiquidity),
            53 => Ok(Self::PerpsV2RemoveLiquidity),
            54 => Ok(Self::MoonshotWrappedBuy),
            55 => Ok(Self::MoonshotWrappedSell),
            56 => Ok(Self::StabbleStableSwap),
            57 => Ok(Self::StabbleWeightedSwap),
            58 => Ok(Self::Obric {
                x_to_y: Decode::decode(r)?,
            }),
            59 => Ok(Self::FoxBuyFromEstimatedCost),
            60 => Ok(Self::FoxClaimPartial {
                is_y: Decode::decode(r)?,
            }),
            61 => Ok(Self::SolFi {
                is_quote_to_base: Decode::decode(r)?,
            }),
            62 => Ok(Self::SolayerDelegateNoInit),
            63 => Ok(Self::SolayerUndelegateNoInit),
            64 => Ok(Self::TokenMill {
                side: Decode::decode(r)?,
            }),
            65 => Ok(Self::DaosFunBuy),
            66 => Ok(Self::DaosFunSell),
            67 => Ok(Self::ZeroFi),
            68 => Ok(Self::StakeDexWithdrawWrappedSol),
            69 => Ok(Self::VirtualsBuy),
            70 => Ok(Self::VirtualsSell),
            71 => Ok(Self::Perena {
                in_index: Decode::decode(r)?,
                out_index: Decode::decode(r)?,
            }),
            72 => Ok(Self::PumpSwapBuy),
            73 => Ok(Self::PumpSwapSell),
            74 => Ok(Self::Gamma),
            75 => Ok(Self::MeteoraDlmmSwapV2 {
                remaining_accounts_info: Decode::decode(r)?,
            }),
            76 => Ok(Self::Woofi),
            77 => Ok(Self::MeteoraDammV2),
            78 => Ok(Self::MeteoraDynamicBondingCurveSwap),
            79 => Ok(Self::StabbleStableSwapV2),
            80 => Ok(Self::StabbleWeightedSwapV2),
            81 => Ok(Self::RaydiumLaunchlabBuy {
                share_fee_rate: Decode::decode(r)?,
            }),
            82 => Ok(Self::RaydiumLaunchlabSell {
                share_fee_rate: Decode::decode(r)?,
            }),
            83 => Ok(Self::BoopdotfunWrappedBuy),
            84 => Ok(Self::BoopdotfunWrappedSell),
            85 => Ok(Self::Plasma {
                side: Decode::decode(r)?,
            }),
            86 => Ok(Self::GoonFi {
                is_bid: Decode::decode(r)?,
                blacklist_bump: Decode::decode(r)?,
            }),
            87 => Ok(Self::HumidiFi {
                swap_id: Decode::decode(r)?,
                is_base_to_quote: Decode::decode(r)?,
            }),
            88 => Ok(Self::MeteoraDynamicBondingCurveSwapWithRemainingAccounts),
            89 => Ok(Self::TesseraV {
                side: Decode::decode(r)?,
            }),
            90 => Ok(Self::PumpWrappedBuyV2),
            91 => Ok(Self::PumpWrappedSellV2),
            92 => Ok(Self::PumpSwapBuyV2),
            93 => Ok(Self::PumpSwapSellV2),
            94 => Ok(Self::Heaven {
                a_to_b: Decode::decode(r)?,
            }),
            95 => Ok(Self::SolFiV2 {
                is_quote_to_base: Decode::decode(r)?,
            }),
            96 => Ok(Self::Aquifer),
            97 => Ok(Self::PumpWrappedBuyV3),
            98 => Ok(Self::PumpWrappedSellV3),
            99 => Ok(Self::PumpSwapBuyV3),
            100 => Ok(Self::PumpSwapSellV3),
            101 => Ok(Self::JupiterLendDeposit),
            102 => Ok(Self::JupiterLendRedeem),
            103 => Ok(Self::DefiTuna {
                a_to_b: Decode::decode(r)?,
                remaining_accounts_info: Decode::decode(r)?,
            }),
            104 => Ok(Self::AlphaQ {
                a_to_b: Decode::decode(r)?,
            }),
            105 => Ok(Self::RaydiumV2),
            106 => Ok(Self::SarosDlmm {
                swap_for_y: Decode::decode(r)?,
            }),
            107 => Ok(Self::Futarchy {
                side: Decode::decode(r)?,
            }),
            108 => Ok(Self::MeteoraDammV2WithRemainingAccounts),
            109 => Ok(Self::Obsidian),
            110 => Ok(Self::WhaleStreet {
                side: Decode::decode(r)?,
            }),
            111 => Ok(Self::DynamicV1 {
                candidate_swaps: Decode::decode(r)?,
                best_position: Decode::decode(r)?,
            }),
            112 => Ok(Self::PumpWrappedBuyV4),
            113 => Ok(Self::PumpWrappedSellV4),
            114 => Ok(Self::CarrotIssue),
            115 => Ok(Self::CarrotRedeem),
            116 => Ok(Self::Manifest {
                side: Decode::decode(r)?,
            }),
            117 => Ok(Self::BisonFi {
                a_to_b: Decode::decode(r)?,
            }),
            118 => Ok(Self::HumidiFiV2 {
                swap_id: Decode::decode(r)?,
                is_base_to_quote: Decode::decode(r)?,
            }),
            119 => Ok(Self::PerenaStar {
                is_mint: Decode::decode(r)?,
            }),
            120 => Ok(Self::JupiterRfqV2 {
                side: Decode::decode(r)?,
                fill_data: Decode::decode(r)?,
            }),
            121 => Ok(Self::GoonFiV2 {
                is_bid: Decode::decode(r)?,
            }),
            122 => Ok(Self::Scorch {
                swap_id: Decode::decode(r)?,
            }),
            123 => Ok(Self::VaultLiquidUnstake {
                lst_amounts: Decode::decode(r)?,
                seed: Decode::decode(r)?,
            }),
            124 => Ok(Self::XOrca),
            125 => Ok(Self::Quantum {
                side: Decode::decode(r)?,
            }),
            126 => Ok(Self::WhaleStreetV2 {
                side: Decode::decode(r)?,
                auth_amount_in: Decode::decode(r)?,
                auth: Decode::decode(r)?,
            }),
            127 => Ok(Self::Riptide {
                amount_is_token_a: Decode::decode(r)?,
            }),
            128 => Ok(Self::RunnerRodeo),
            129 => Ok(Self::TaurusFi {
                is_base_in: Decode::decode(r)?,
            }),
            130 => Ok(Self::Omnipair),
            131 => Ok(Self::MSwap),
            132 => Ok(Self::Hylo {
                swap_type: Decode::decode(r)?,
            }),
            133 => Ok(Self::VoltrDeposit),
            134 => Ok(Self::VoltrWithdraw),
            135 => Ok(Self::SanctumSV2 {
                src_lst_value_calc_accs: Decode::decode(r)?,
                dst_lst_value_calc_accs: Decode::decode(r)?,
                src_lst_index: Decode::decode(r)?,
                dst_lst_index: Decode::decode(r)?,
            }),
            136 => Ok(Self::LemmingsFi {
                is_base_in: Decode::decode(r)?,
            }),
            137 => Ok(Self::ScaleVmmBuy),
            138 => Ok(Self::ScaleVmmSell),
            139 => Ok(Self::ScaleAmmBuy),
            140 => Ok(Self::ScaleAmmSell),
            141 => Ok(Self::BisonFiV2 {
                a_to_b: Decode::decode(r)?,
            }),
            142 => Ok(Self::Trends),
            143 => Ok(Self::HumaDeposit),
            144 => Ok(Self::HumaInstantWithdraw),
            145 => Ok(Self::Kipseli {
                is_base_to_quote: Decode::decode(r)?,
            }),
            146 => Ok(Self::DynamicV2 {
                candidate_swaps: Decode::decode(r)?,
                max_split_quote_calls: Decode::decode(r)?,
                max_split_candidates: Decode::decode(r)?,
            }),
            147 => Ok(Self::PumpSwapBuyV3WithCashbackClaim),
            148 => Ok(Self::PumpSwapSellV3WithCashbackClaim),
            149 => Ok(Self::PumpWrappedBuyV4WithCashbackClaim),
            150 => Ok(Self::PumpWrappedSellV4WithCashbackClaim),
            151 => Ok(Self::GoonFiV3 {
                is_bid: Decode::decode(r)?,
            }),
            152 => Ok(Self::PumpWrappedBuyV5 {
                claim_cashback: Decode::decode(r)?,
            }),
            153 => Ok(Self::PumpWrappedSellV5 {
                claim_cashback: Decode::decode(r)?,
            }),
            154 => Ok(Self::ZeroFiSwapV2),
            155 => Ok(Self::BisonFiPredict {
                side: Decode::decode(r)?,
                is_buy: Decode::decode(r)?,
            }),
            156 => Ok(Self::ByrealDynamicV3),
            157 => Ok(Self::Flux {
                swap_id: Decode::decode(r)?,
                base_to_quote: Decode::decode(r)?,
            }),
            158 => Ok(Self::VaultLiquidSellLst),
            159 => Ok(Self::VaultLiquidBuyLst {
                lst_amount: Decode::decode(r)?,
            }),
            160 => Ok(Self::KipseliV2 {
                is_base_to_quote: Decode::decode(r)?,
            }),
            161 => Ok(Self::Deriverse {
                side: Decode::decode(r)?,
                instr_id: Decode::decode(r)?,
            }),
            162 => Ok(Self::Hadron {
                is_x: Decode::decode(r)?,
            }),
            163 => Ok(Self::BinaryFi),
            164 => Ok(Self::Metric {
                zero_for_one: Decode::decode(r)?,
            }),
            165 => Ok(Self::JupiterLendDexSwap {
                swap0to1: Decode::decode(r)?,
            }),
            166 => Ok(Self::Gatorswap {
                base_to_quote: Decode::decode(r)?,
            }),
            167 => Ok(Self::Flint {
                is_global: Decode::decode(r)?,
                taker_buy: Decode::decode(r)?,
            }),
            168 => Ok(Self::Denali {
                base_to_quote: Decode::decode(r)?,
            }),
            169 => Ok(Self::PerenaStarV2Deposit),
            170 => Ok(Self::PerenaStarV2WithdrawFromExternal {
                external_liquidity_source: Decode::decode(r)?,
            }),
            171 => Ok(Self::SanctumSols {
                swap_type: Decode::decode(r)?,
            }),
            172 => Ok(Self::HyloV2 {
                swap_type: Decode::decode(r)?,
            }),
            173 => Ok(Self::SanctumPamm),
            174 => Ok(Self::Archer {
                side: Decode::decode(r)?,
            }),
            175 => Ok(Self::TrenchWrappedBuy),
            176 => Ok(Self::TrenchWrappedSell),
            177 => Ok(Self::BisonFiMarketBacked {
                a_to_b: Decode::decode(r)?,
            }),
            178 => Ok(Self::TesseraVV2 {
                side: Decode::decode(r)?,
            }),
            179 => Ok(Self::Stableswap),
            180 => Ok(Self::BinaryFiV2),
            181 => Ok(Self::KipseliV3 {
                is_base_to_quote: Decode::decode(r)?,
            }),
            182 => Ok(Self::PerenaStarV2TrancheDeposit {
                kind: Decode::decode(r)?,
            }),
            183 => Ok(Self::PerenaStarV2TrancheWithdrawFromExternal {
                kind: Decode::decode(r)?,
                external_liquidity_source: Decode::decode(r)?,
            }),
            184 => Ok(Self::Quay {
                sell_base: Decode::decode(r)?,
            }),
            185 => Ok(Self::HumidiFiRouter {
                claimed_ms: Decode::decode(r)?,
                seed_rng: Decode::decode(r)?,
                token: Decode::decode(r)?,
                is_base_to_quote: Decode::decode(r)?,
            }),
            186 => Ok(Self::HumidiFiRouterV2 {
                router_id: Decode::decode(r)?,
                claimed_ms: Decode::decode(r)?,
                seed_rng: Decode::decode(r)?,
                token: Decode::decode(r)?,
                is_base_to_quote: Decode::decode(r)?,
            }),
            187 => Ok(Self::PumpWrappedBuyV6 {
                claim_cashback: Decode::decode(r)?,
                allow_partial_fill: Decode::decode(r)?,
            }),
            188 => Ok(Self::HyloRouter),
            189 => Ok(Self::Memefun {
                quote_to_base: Decode::decode(r)?,
            }),
            190 => Ok(Self::HumidiFiRouterV3 {
                router_id: Decode::decode(r)?,
                generation: Decode::decode(r)?,
                minted: Decode::decode(r)?,
                expiry: Decode::decode(r)?,
                seed_rng: Decode::decode(r)?,
                token: Decode::decode(r)?,
                is_base_to_quote: Decode::decode(r)?,
            }),
            191 => Ok(Self::PumpWrappedBuyV7 {
                allow_partial_fill: Decode::decode(r)?,
                close_user_volume_accumulator: Decode::decode(r)?,
            }),
            192 => Ok(Self::PumpWrappedSellV6 {
                close_user_volume_accumulator: Decode::decode(r)?,
            }),
            193 => Ok(Self::PumpSwapBuyV4 {
                close_user_volume_accumulator: Decode::decode(r)?,
            }),
            194 => Ok(Self::PumpSwapSellV4 {
                close_user_volume_accumulator: Decode::decode(r)?,
            }),
            195 => Ok(Self::ZeroFiSwapV3),
            196 => Ok(Self::DenaliV2 {
                base_to_quote: Decode::decode(r)?,
            }),
            197 => Ok(Self::QuantumV2 {
                side: Decode::decode(r)?,
            }),
            198 => Ok(Self::DrFraudsworthSolBuy),
            199 => Ok(Self::DrFraudsworthSolSell {
                is_zig: Decode::decode(r)?,
            }),
            200 => Ok(Self::DrFraudsworthSplBuy),
            201 => Ok(Self::DrFraudsworthSplSell),
            202 => Ok(Self::DrFraudsworthVaultConvert),
            203 => Ok(Self::BisonFiMarketBackedV2 {
                a_to_b: Decode::decode(r)?,
            }),
            204 => Ok(Self::GoonFiV4 {
                is_bid: Decode::decode(r)?,
            }),
            205 => Ok(Self::BisonFiMarketBackedV3 {
                a_to_b: Decode::decode(r)?,
            }),
            206 => Ok(Self::KipseliV4 {
                is_base_to_quote: Decode::decode(r)?,
            }),
            207 => Ok(Self::ScorchV2 {
                swap_id: Decode::decode(r)?,
            }),
            208 => Ok(Self::TesseraVV3 {
                side: Decode::decode(r)?,
            }),
            209 => Ok(Self::QuantumV3 {
                side: Decode::decode(r)?,
            }),
            210 => Ok(Self::MeteoraDlmmPro {
                remaining_accounts_info: Decode::decode(r)?,
            }),
            _ => Err(Error::UnknownVariant),
        }
    }
}
impl Swap {
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Saber => "Saber",
            Self::SaberAddDecimalsDeposit => "SaberAddDecimalsDeposit",
            Self::SaberAddDecimalsWithdraw => "SaberAddDecimalsWithdraw",
            Self::TokenSwap => "TokenSwap",
            Self::Sencha => "Sencha",
            Self::Step => "Step",
            Self::Cropper => "Cropper",
            Self::Raydium => "Raydium",
            Self::Crema { .. } => "Crema",
            Self::Lifinity => "Lifinity",
            Self::Mercurial => "Mercurial",
            Self::Cykura => "Cykura",
            Self::Serum { .. } => "Serum",
            Self::MarinadeDeposit => "MarinadeDeposit",
            Self::MarinadeUnstake => "MarinadeUnstake",
            Self::Aldrin { .. } => "Aldrin",
            Self::AldrinV2 { .. } => "AldrinV2",
            Self::Whirlpool { .. } => "Whirlpool",
            Self::Invariant { .. } => "Invariant",
            Self::Meteora => "Meteora",
            Self::GooseFX => "GooseFX",
            Self::DeltaFi { .. } => "DeltaFi",
            Self::Balansol => "Balansol",
            Self::MarcoPolo { .. } => "MarcoPolo",
            Self::Dradex { .. } => "Dradex",
            Self::LifinityV2 => "LifinityV2",
            Self::RaydiumClmm => "RaydiumClmm",
            Self::Openbook { .. } => "Openbook",
            Self::Phoenix { .. } => "Phoenix",
            Self::Symmetry { .. } => "Symmetry",
            Self::TokenSwapV2 => "TokenSwapV2",
            Self::HeliumTreasuryManagementRedeemV0 => "HeliumTreasuryManagementRedeemV0",
            Self::StakeDexStakeWrappedSol => "StakeDexStakeWrappedSol",
            Self::StakeDexSwapViaStake { .. } => "StakeDexSwapViaStake",
            Self::GooseFXV2 => "GooseFXV2",
            Self::Perps => "Perps",
            Self::PerpsAddLiquidity => "PerpsAddLiquidity",
            Self::PerpsRemoveLiquidity => "PerpsRemoveLiquidity",
            Self::MeteoraDlmm => "MeteoraDlmm",
            Self::OpenBookV2 { .. } => "OpenBookV2",
            Self::RaydiumClmmV2 => "RaydiumClmmV2",
            Self::StakeDexPrefundWithdrawStakeAndDepositStake { .. } => {
                "StakeDexPrefundWithdrawStakeAndDepositStake"
            }
            Self::Clone { .. } => "Clone",
            Self::SanctumS { .. } => "SanctumS",
            Self::SanctumSAddLiquidity { .. } => "SanctumSAddLiquidity",
            Self::SanctumSRemoveLiquidity { .. } => "SanctumSRemoveLiquidity",
            Self::RaydiumCP => "RaydiumCP",
            Self::WhirlpoolSwapV2 { .. } => "WhirlpoolSwapV2",
            Self::OneIntro => "OneIntro",
            Self::PumpWrappedBuy => "PumpWrappedBuy",
            Self::PumpWrappedSell => "PumpWrappedSell",
            Self::PerpsV2 => "PerpsV2",
            Self::PerpsV2AddLiquidity => "PerpsV2AddLiquidity",
            Self::PerpsV2RemoveLiquidity => "PerpsV2RemoveLiquidity",
            Self::MoonshotWrappedBuy => "MoonshotWrappedBuy",
            Self::MoonshotWrappedSell => "MoonshotWrappedSell",
            Self::StabbleStableSwap => "StabbleStableSwap",
            Self::StabbleWeightedSwap => "StabbleWeightedSwap",
            Self::Obric { .. } => "Obric",
            Self::FoxBuyFromEstimatedCost => "FoxBuyFromEstimatedCost",
            Self::FoxClaimPartial { .. } => "FoxClaimPartial",
            Self::SolFi { .. } => "SolFi",
            Self::SolayerDelegateNoInit => "SolayerDelegateNoInit",
            Self::SolayerUndelegateNoInit => "SolayerUndelegateNoInit",
            Self::TokenMill { .. } => "TokenMill",
            Self::DaosFunBuy => "DaosFunBuy",
            Self::DaosFunSell => "DaosFunSell",
            Self::ZeroFi => "ZeroFi",
            Self::StakeDexWithdrawWrappedSol => "StakeDexWithdrawWrappedSol",
            Self::VirtualsBuy => "VirtualsBuy",
            Self::VirtualsSell => "VirtualsSell",
            Self::Perena { .. } => "Perena",
            Self::PumpSwapBuy => "PumpSwapBuy",
            Self::PumpSwapSell => "PumpSwapSell",
            Self::Gamma => "Gamma",
            Self::MeteoraDlmmSwapV2 { .. } => "MeteoraDlmmSwapV2",
            Self::Woofi => "Woofi",
            Self::MeteoraDammV2 => "MeteoraDammV2",
            Self::MeteoraDynamicBondingCurveSwap => "MeteoraDynamicBondingCurveSwap",
            Self::StabbleStableSwapV2 => "StabbleStableSwapV2",
            Self::StabbleWeightedSwapV2 => "StabbleWeightedSwapV2",
            Self::RaydiumLaunchlabBuy { .. } => "RaydiumLaunchlabBuy",
            Self::RaydiumLaunchlabSell { .. } => "RaydiumLaunchlabSell",
            Self::BoopdotfunWrappedBuy => "BoopdotfunWrappedBuy",
            Self::BoopdotfunWrappedSell => "BoopdotfunWrappedSell",
            Self::Plasma { .. } => "Plasma",
            Self::GoonFi { .. } => "GoonFi",
            Self::HumidiFi { .. } => "HumidiFi",
            Self::MeteoraDynamicBondingCurveSwapWithRemainingAccounts => {
                "MeteoraDynamicBondingCurveSwapWithRemainingAccounts"
            }
            Self::TesseraV { .. } => "TesseraV",
            Self::PumpWrappedBuyV2 => "PumpWrappedBuyV2",
            Self::PumpWrappedSellV2 => "PumpWrappedSellV2",
            Self::PumpSwapBuyV2 => "PumpSwapBuyV2",
            Self::PumpSwapSellV2 => "PumpSwapSellV2",
            Self::Heaven { .. } => "Heaven",
            Self::SolFiV2 { .. } => "SolFiV2",
            Self::Aquifer => "Aquifer",
            Self::PumpWrappedBuyV3 => "PumpWrappedBuyV3",
            Self::PumpWrappedSellV3 => "PumpWrappedSellV3",
            Self::PumpSwapBuyV3 => "PumpSwapBuyV3",
            Self::PumpSwapSellV3 => "PumpSwapSellV3",
            Self::JupiterLendDeposit => "JupiterLendDeposit",
            Self::JupiterLendRedeem => "JupiterLendRedeem",
            Self::DefiTuna { .. } => "DefiTuna",
            Self::AlphaQ { .. } => "AlphaQ",
            Self::RaydiumV2 => "RaydiumV2",
            Self::SarosDlmm { .. } => "SarosDlmm",
            Self::Futarchy { .. } => "Futarchy",
            Self::MeteoraDammV2WithRemainingAccounts => "MeteoraDammV2WithRemainingAccounts",
            Self::Obsidian => "Obsidian",
            Self::WhaleStreet { .. } => "WhaleStreet",
            Self::DynamicV1 { .. } => "DynamicV1",
            Self::PumpWrappedBuyV4 => "PumpWrappedBuyV4",
            Self::PumpWrappedSellV4 => "PumpWrappedSellV4",
            Self::CarrotIssue => "CarrotIssue",
            Self::CarrotRedeem => "CarrotRedeem",
            Self::Manifest { .. } => "Manifest",
            Self::BisonFi { .. } => "BisonFi",
            Self::HumidiFiV2 { .. } => "HumidiFiV2",
            Self::PerenaStar { .. } => "PerenaStar",
            Self::JupiterRfqV2 { .. } => "JupiterRfqV2",
            Self::GoonFiV2 { .. } => "GoonFiV2",
            Self::Scorch { .. } => "Scorch",
            Self::VaultLiquidUnstake { .. } => "VaultLiquidUnstake",
            Self::XOrca => "XOrca",
            Self::Quantum { .. } => "Quantum",
            Self::WhaleStreetV2 { .. } => "WhaleStreetV2",
            Self::Riptide { .. } => "Riptide",
            Self::RunnerRodeo => "RunnerRodeo",
            Self::TaurusFi { .. } => "TaurusFi",
            Self::Omnipair => "Omnipair",
            Self::MSwap => "MSwap",
            Self::Hylo { .. } => "Hylo",
            Self::VoltrDeposit => "VoltrDeposit",
            Self::VoltrWithdraw => "VoltrWithdraw",
            Self::SanctumSV2 { .. } => "SanctumSV2",
            Self::LemmingsFi { .. } => "LemmingsFi",
            Self::ScaleVmmBuy => "ScaleVmmBuy",
            Self::ScaleVmmSell => "ScaleVmmSell",
            Self::ScaleAmmBuy => "ScaleAmmBuy",
            Self::ScaleAmmSell => "ScaleAmmSell",
            Self::BisonFiV2 { .. } => "BisonFiV2",
            Self::Trends => "Trends",
            Self::HumaDeposit => "HumaDeposit",
            Self::HumaInstantWithdraw => "HumaInstantWithdraw",
            Self::Kipseli { .. } => "Kipseli",
            Self::DynamicV2 { .. } => "DynamicV2",
            Self::PumpSwapBuyV3WithCashbackClaim => "PumpSwapBuyV3WithCashbackClaim",
            Self::PumpSwapSellV3WithCashbackClaim => "PumpSwapSellV3WithCashbackClaim",
            Self::PumpWrappedBuyV4WithCashbackClaim => "PumpWrappedBuyV4WithCashbackClaim",
            Self::PumpWrappedSellV4WithCashbackClaim => "PumpWrappedSellV4WithCashbackClaim",
            Self::GoonFiV3 { .. } => "GoonFiV3",
            Self::PumpWrappedBuyV5 { .. } => "PumpWrappedBuyV5",
            Self::PumpWrappedSellV5 { .. } => "PumpWrappedSellV5",
            Self::ZeroFiSwapV2 => "ZeroFiSwapV2",
            Self::BisonFiPredict { .. } => "BisonFiPredict",
            Self::ByrealDynamicV3 => "ByrealDynamicV3",
            Self::Flux { .. } => "Flux",
            Self::VaultLiquidSellLst => "VaultLiquidSellLst",
            Self::VaultLiquidBuyLst { .. } => "VaultLiquidBuyLst",
            Self::KipseliV2 { .. } => "KipseliV2",
            Self::Deriverse { .. } => "Deriverse",
            Self::Hadron { .. } => "Hadron",
            Self::BinaryFi => "BinaryFi",
            Self::Metric { .. } => "Metric",
            Self::JupiterLendDexSwap { .. } => "JupiterLendDexSwap",
            Self::Gatorswap { .. } => "Gatorswap",
            Self::Flint { .. } => "Flint",
            Self::Denali { .. } => "Denali",
            Self::PerenaStarV2Deposit => "PerenaStarV2Deposit",
            Self::PerenaStarV2WithdrawFromExternal { .. } => "PerenaStarV2WithdrawFromExternal",
            Self::SanctumSols { .. } => "SanctumSols",
            Self::HyloV2 { .. } => "HyloV2",
            Self::SanctumPamm => "SanctumPamm",
            Self::Archer { .. } => "Archer",
            Self::TrenchWrappedBuy => "TrenchWrappedBuy",
            Self::TrenchWrappedSell => "TrenchWrappedSell",
            Self::BisonFiMarketBacked { .. } => "BisonFiMarketBacked",
            Self::TesseraVV2 { .. } => "TesseraVV2",
            Self::Stableswap => "Stableswap",
            Self::BinaryFiV2 => "BinaryFiV2",
            Self::KipseliV3 { .. } => "KipseliV3",
            Self::PerenaStarV2TrancheDeposit { .. } => "PerenaStarV2TrancheDeposit",
            Self::PerenaStarV2TrancheWithdrawFromExternal { .. } => {
                "PerenaStarV2TrancheWithdrawFromExternal"
            }
            Self::Quay { .. } => "Quay",
            Self::HumidiFiRouter { .. } => "HumidiFiRouter",
            Self::HumidiFiRouterV2 { .. } => "HumidiFiRouterV2",
            Self::PumpWrappedBuyV6 { .. } => "PumpWrappedBuyV6",
            Self::HyloRouter => "HyloRouter",
            Self::Memefun { .. } => "Memefun",
            Self::HumidiFiRouterV3 { .. } => "HumidiFiRouterV3",
            Self::PumpWrappedBuyV7 { .. } => "PumpWrappedBuyV7",
            Self::PumpWrappedSellV6 { .. } => "PumpWrappedSellV6",
            Self::PumpSwapBuyV4 { .. } => "PumpSwapBuyV4",
            Self::PumpSwapSellV4 { .. } => "PumpSwapSellV4",
            Self::ZeroFiSwapV3 => "ZeroFiSwapV3",
            Self::DenaliV2 { .. } => "DenaliV2",
            Self::QuantumV2 { .. } => "QuantumV2",
            Self::DrFraudsworthSolBuy => "DrFraudsworthSolBuy",
            Self::DrFraudsworthSolSell { .. } => "DrFraudsworthSolSell",
            Self::DrFraudsworthSplBuy => "DrFraudsworthSplBuy",
            Self::DrFraudsworthSplSell => "DrFraudsworthSplSell",
            Self::DrFraudsworthVaultConvert => "DrFraudsworthVaultConvert",
            Self::BisonFiMarketBackedV2 { .. } => "BisonFiMarketBackedV2",
            Self::GoonFiV4 { .. } => "GoonFiV4",
            Self::BisonFiMarketBackedV3 { .. } => "BisonFiMarketBackedV3",
            Self::KipseliV4 { .. } => "KipseliV4",
            Self::ScorchV2 { .. } => "ScorchV2",
            Self::TesseraVV3 { .. } => "TesseraVV3",
            Self::QuantumV3 { .. } => "QuantumV3",
            Self::MeteoraDlmmPro { .. } => "MeteoraDlmmPro",
        }
    }
}
