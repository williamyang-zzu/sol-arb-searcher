//! GENERATED from the hash-pinned on-chain IDL by tests/router-branches/generate-okx-schema.py.
//! Typed syntax only: a decoded enum does not establish account binding or prediction support.
#![allow(clippy::enum_variant_names, clippy::too_many_lines)]
use super::{Decode, Error, Reader};
pub const IDL_SHA256: &str = "2984309d31f11ed1ce0c3cb563c824ab196c9e68cb3a3ab540fd12b1bd94ec13";
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AccountsType {
    TransferHookInput,
    TransferHookOutput,
}
impl Decode for AccountsType {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        match u8::decode(r)? {
            0 => Ok(Self::TransferHookInput),
            1 => Ok(Self::TransferHookOutput),
            _ => Err(Error::UnknownVariant),
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Dex {
    SplTokenSwap,
    StableSwap,
    Whirlpool,
    MeteoraDynamicpool,
    GoonfiV2WithSig,
    RaydiumStableSwap,
    RaydiumClmmSwap,
    AldrinExchangeV1,
    AldrinExchangeV2,
    LifinityV1,
    LifinityV2,
    RaydiumClmmSwapV2,
    FluxBeam,
    MeteoraDlmm,
    RaydiumCpmmSwap,
    OpenBookV2,
    WhirlpoolV2,
    Phoenix,
    ObricV2,
    SanctumAddLiq,
    SanctumRemoveLiq,
    SanctumNonWsolSwap,
    SanctumWsolSwap,
    PumpfunBuy {
        is_cash_back: bool,
    },
    PumpfunSell {
        is_cash_back: bool,
    },
    StabbleSwap,
    SanctumRouter,
    MeteoraVaultDeposit,
    MeteoraVaultWithdraw,
    Saros,
    MeteoraLst,
    Solfi,
    QualiaSwap,
    Zerofi,
    PumpfunammBuy {
        is_cash_back: bool,
    },
    PumpfunammSell {
        is_cash_back: bool,
    },
    Virtuals,
    VertigoBuy,
    VertigoSell,
    PerpetualsAddLiq,
    PerpetualsRemoveLiq,
    PerpetualsSwap,
    RaydiumLaunchpad,
    LetsBonkFun,
    Woofi,
    MeteoraDbc,
    MeteoraDlmmSwap2,
    MeteoraDAMMV2,
    Gavel,
    BoopfunBuy,
    BoopfunSell,
    MeteoraDbc2,
    GooseFX,
    Dooar,
    Numeraire,
    SaberDecimalWrapperDeposit,
    SaberDecimalWrapperWithdraw,
    SarosDlmm,
    OneDexSwap,
    Manifest,
    ByrealClmm,
    PancakeSwapV3Swap,
    PancakeSwapV3SwapV2,
    Tessera,
    SolRfq {
        rfq_id: u64,
        expected_maker_amount: u64,
        expected_taker_amount: u64,
        maker_send_amount: u64,
        taker_send_amount: u64,
        expiry: u64,
        maker_use_native_sol: bool,
        taker_use_native_sol: bool,
    },
    Humidifi,
    HeavenBuy,
    HeavenSell,
    SolfiV2,
    Goonfi,
    MoonitBuy,
    MoonitSell,
    RaydiumSwapV2,
    Whalestreet,
    SugarMoneyBuy {
        bonding_curve_bump: u8,
        bonding_curve_sol_associated_account_bump: u8,
    },
    SugarMoneySell {
        bonding_curve_bump: u8,
        bonding_curve_sol_associated_account_bump: u8,
    },
    MeteoraDAMMV2Swap2,
    AlphaQ,
    FutarchyAmm,
    PumpfunBuyV2,
    PumpfunSellV2,
    HumidifiSwap2 {
        swap_id: u64,
    },
    Scorch {
        id: u128,
    },
    JupiterLendDeposit,
    JupiterLendRedeem,
    TaurusFi,
    BisonFi,
    GoonfiV2,
    Quantum,
    BoopfunBuy2,
    BoopfunSell2,
    ByrealClmm2,
    Dooar2,
    HeavenBuy2,
    HeavenSell2,
    MoonitBuy2,
    MoonitSell2,
    SaberDecimalWrapperDeposit2,
    SaberDecimalWrapperWithdraw2,
    ByrealPropAmm,
    SanctumPrefundSwapViaStake {
        swap_id: u64,
    },
    AbyssAmm,
    Aquifer,
    WhalestreetV2 {
        auth_amount_in: u64,
        auth: u64,
    },
    SolfiV2WithSig {
        unix_timestamp: u64,
        msg_amount_in: u64,
        expect_amount_out: u64,
        slippage: u16,
        user_request_slot: u64,
        signature: [u8; 64],
        recovery_id: u8,
    },
    FusionAmm,
    ScaleAmmBuy,
    ScaleAmmSell,
    ScaleVmmBuy,
    ScaleVmmSell,
    PumpfunBuy3,
    PumpfunSell3,
    PumpfunammBuy2,
    PumpfunammSell2,
    Riptide,
    ZerofiSwapV2,
    TaurusFiV2,
    SolRfqV2 {
        taker_side: RfqSide,
        rfq_id: u64,
        expire_at: i64,
        levels: Vec<RfqLevel>,
    },
    FluxMM {
        swap_id: u64,
    },
    MeteoraDlmmSwap2Hook {
        remaining_accounts_info: RemainingAccountsInfo,
        bin_array_count: u8,
    },
    BisonFiWithSig {
        unix_timestamp: u64,
        msg_amount_in: u64,
        expect_amount_out: u64,
        slippage: u16,
        user_request_slot: u64,
        signature: [u8; 64],
        recovery_id: u8,
    },
    MeteoraDbcSwapWithHook {
        base_hook_count: u8,
    },
    ZerofiSwapV4,
    Moonpay,
    BinaryFi,
    Archer {
        maker_book_count: u8,
    },
    DynamicRouteV1(DynamicRouteSpec),
    Flint,
    RaydiumStableSwapV2,
    Kipseli,
    Hadron,
    DenaliPropAmm,
    ZerofiWithSig {
        signature: [u8; 40],
    },
    Native {
        quote_data: Vec<u8>,
    },
    HumidifiSwapRouter {
        router_id: u64,
        claimed_ms: u64,
        seed_rng: [u8; 32],
        token: [u8; 16],
        end_user: [u8; 32],
    },
    Deriverse,
    MSwap,
    ByrealClmm3,
    JupiterLendAmm {
        oracle_accounts_count: u8,
    },
    Flowdesk,
    TesseraV2,
    GatorSwap {
        tox_engaged: bool,
        ref_account_count: u8,
        seq: u64,
        signature: [u8; 64],
        has_fee_mint: bool,
    },
    NativePamm,
    PumpfunBuyV3,
    PumpfunSellV3,
    PumpswapBuyV2,
    PumpswapSellV2,
    SendfunLaunchpad,
    SendfunDexAmm,
    Obsidian,
    PumpMultiHop {
        hop_count: u8,
    },
    ObsidianV1,
    MeteoraDlmmPro,
}
impl Decode for Dex {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        match u8::decode(r)? {
            0 => Ok(Self::SplTokenSwap),
            1 => Ok(Self::StableSwap),
            2 => Ok(Self::Whirlpool),
            3 => Ok(Self::MeteoraDynamicpool),
            4 => Ok(Self::GoonfiV2WithSig),
            5 => Ok(Self::RaydiumStableSwap),
            6 => Ok(Self::RaydiumClmmSwap),
            7 => Ok(Self::AldrinExchangeV1),
            8 => Ok(Self::AldrinExchangeV2),
            9 => Ok(Self::LifinityV1),
            10 => Ok(Self::LifinityV2),
            11 => Ok(Self::RaydiumClmmSwapV2),
            12 => Ok(Self::FluxBeam),
            13 => Ok(Self::MeteoraDlmm),
            14 => Ok(Self::RaydiumCpmmSwap),
            15 => Ok(Self::OpenBookV2),
            16 => Ok(Self::WhirlpoolV2),
            17 => Ok(Self::Phoenix),
            18 => Ok(Self::ObricV2),
            19 => Ok(Self::SanctumAddLiq),
            20 => Ok(Self::SanctumRemoveLiq),
            21 => Ok(Self::SanctumNonWsolSwap),
            22 => Ok(Self::SanctumWsolSwap),
            23 => Ok(Self::PumpfunBuy {
                is_cash_back: Decode::decode(r)?,
            }),
            24 => Ok(Self::PumpfunSell {
                is_cash_back: Decode::decode(r)?,
            }),
            25 => Ok(Self::StabbleSwap),
            26 => Ok(Self::SanctumRouter),
            27 => Ok(Self::MeteoraVaultDeposit),
            28 => Ok(Self::MeteoraVaultWithdraw),
            29 => Ok(Self::Saros),
            30 => Ok(Self::MeteoraLst),
            31 => Ok(Self::Solfi),
            32 => Ok(Self::QualiaSwap),
            33 => Ok(Self::Zerofi),
            34 => Ok(Self::PumpfunammBuy {
                is_cash_back: Decode::decode(r)?,
            }),
            35 => Ok(Self::PumpfunammSell {
                is_cash_back: Decode::decode(r)?,
            }),
            36 => Ok(Self::Virtuals),
            37 => Ok(Self::VertigoBuy),
            38 => Ok(Self::VertigoSell),
            39 => Ok(Self::PerpetualsAddLiq),
            40 => Ok(Self::PerpetualsRemoveLiq),
            41 => Ok(Self::PerpetualsSwap),
            42 => Ok(Self::RaydiumLaunchpad),
            43 => Ok(Self::LetsBonkFun),
            44 => Ok(Self::Woofi),
            45 => Ok(Self::MeteoraDbc),
            46 => Ok(Self::MeteoraDlmmSwap2),
            47 => Ok(Self::MeteoraDAMMV2),
            48 => Ok(Self::Gavel),
            49 => Ok(Self::BoopfunBuy),
            50 => Ok(Self::BoopfunSell),
            51 => Ok(Self::MeteoraDbc2),
            52 => Ok(Self::GooseFX),
            53 => Ok(Self::Dooar),
            54 => Ok(Self::Numeraire),
            55 => Ok(Self::SaberDecimalWrapperDeposit),
            56 => Ok(Self::SaberDecimalWrapperWithdraw),
            57 => Ok(Self::SarosDlmm),
            58 => Ok(Self::OneDexSwap),
            59 => Ok(Self::Manifest),
            60 => Ok(Self::ByrealClmm),
            61 => Ok(Self::PancakeSwapV3Swap),
            62 => Ok(Self::PancakeSwapV3SwapV2),
            63 => Ok(Self::Tessera),
            64 => Ok(Self::SolRfq {
                rfq_id: Decode::decode(r)?,
                expected_maker_amount: Decode::decode(r)?,
                expected_taker_amount: Decode::decode(r)?,
                maker_send_amount: Decode::decode(r)?,
                taker_send_amount: Decode::decode(r)?,
                expiry: Decode::decode(r)?,
                maker_use_native_sol: Decode::decode(r)?,
                taker_use_native_sol: Decode::decode(r)?,
            }),
            65 => Ok(Self::Humidifi),
            66 => Ok(Self::HeavenBuy),
            67 => Ok(Self::HeavenSell),
            68 => Ok(Self::SolfiV2),
            69 => Ok(Self::Goonfi),
            70 => Ok(Self::MoonitBuy),
            71 => Ok(Self::MoonitSell),
            72 => Ok(Self::RaydiumSwapV2),
            73 => Ok(Self::Whalestreet),
            74 => Ok(Self::SugarMoneyBuy {
                bonding_curve_bump: Decode::decode(r)?,
                bonding_curve_sol_associated_account_bump: Decode::decode(r)?,
            }),
            75 => Ok(Self::SugarMoneySell {
                bonding_curve_bump: Decode::decode(r)?,
                bonding_curve_sol_associated_account_bump: Decode::decode(r)?,
            }),
            76 => Ok(Self::MeteoraDAMMV2Swap2),
            77 => Ok(Self::AlphaQ),
            78 => Ok(Self::FutarchyAmm),
            79 => Ok(Self::PumpfunBuyV2),
            80 => Ok(Self::PumpfunSellV2),
            81 => Ok(Self::HumidifiSwap2 {
                swap_id: Decode::decode(r)?,
            }),
            82 => Ok(Self::Scorch {
                id: Decode::decode(r)?,
            }),
            83 => Ok(Self::JupiterLendDeposit),
            84 => Ok(Self::JupiterLendRedeem),
            85 => Ok(Self::TaurusFi),
            86 => Ok(Self::BisonFi),
            87 => Ok(Self::GoonfiV2),
            88 => Ok(Self::Quantum),
            89 => Ok(Self::BoopfunBuy2),
            90 => Ok(Self::BoopfunSell2),
            91 => Ok(Self::ByrealClmm2),
            92 => Ok(Self::Dooar2),
            93 => Ok(Self::HeavenBuy2),
            94 => Ok(Self::HeavenSell2),
            95 => Ok(Self::MoonitBuy2),
            96 => Ok(Self::MoonitSell2),
            97 => Ok(Self::SaberDecimalWrapperDeposit2),
            98 => Ok(Self::SaberDecimalWrapperWithdraw2),
            99 => Ok(Self::ByrealPropAmm),
            100 => Ok(Self::SanctumPrefundSwapViaStake {
                swap_id: Decode::decode(r)?,
            }),
            101 => Ok(Self::AbyssAmm),
            102 => Ok(Self::Aquifer),
            103 => Ok(Self::WhalestreetV2 {
                auth_amount_in: Decode::decode(r)?,
                auth: Decode::decode(r)?,
            }),
            104 => Ok(Self::SolfiV2WithSig {
                unix_timestamp: Decode::decode(r)?,
                msg_amount_in: Decode::decode(r)?,
                expect_amount_out: Decode::decode(r)?,
                slippage: Decode::decode(r)?,
                user_request_slot: Decode::decode(r)?,
                signature: Decode::decode(r)?,
                recovery_id: Decode::decode(r)?,
            }),
            105 => Ok(Self::FusionAmm),
            106 => Ok(Self::ScaleAmmBuy),
            107 => Ok(Self::ScaleAmmSell),
            108 => Ok(Self::ScaleVmmBuy),
            109 => Ok(Self::ScaleVmmSell),
            110 => Ok(Self::PumpfunBuy3),
            111 => Ok(Self::PumpfunSell3),
            112 => Ok(Self::PumpfunammBuy2),
            113 => Ok(Self::PumpfunammSell2),
            114 => Ok(Self::Riptide),
            115 => Ok(Self::ZerofiSwapV2),
            116 => Ok(Self::TaurusFiV2),
            117 => Ok(Self::SolRfqV2 {
                taker_side: Decode::decode(r)?,
                rfq_id: Decode::decode(r)?,
                expire_at: Decode::decode(r)?,
                levels: Decode::decode(r)?,
            }),
            118 => Ok(Self::FluxMM {
                swap_id: Decode::decode(r)?,
            }),
            119 => Ok(Self::MeteoraDlmmSwap2Hook {
                remaining_accounts_info: Decode::decode(r)?,
                bin_array_count: Decode::decode(r)?,
            }),
            120 => Ok(Self::BisonFiWithSig {
                unix_timestamp: Decode::decode(r)?,
                msg_amount_in: Decode::decode(r)?,
                expect_amount_out: Decode::decode(r)?,
                slippage: Decode::decode(r)?,
                user_request_slot: Decode::decode(r)?,
                signature: Decode::decode(r)?,
                recovery_id: Decode::decode(r)?,
            }),
            121 => Ok(Self::MeteoraDbcSwapWithHook {
                base_hook_count: Decode::decode(r)?,
            }),
            122 => Ok(Self::ZerofiSwapV4),
            123 => Ok(Self::Moonpay),
            124 => Ok(Self::BinaryFi),
            125 => Ok(Self::Archer {
                maker_book_count: Decode::decode(r)?,
            }),
            126 => Ok(Self::DynamicRouteV1(Decode::decode(r)?)),
            127 => Ok(Self::Flint),
            128 => Ok(Self::RaydiumStableSwapV2),
            129 => Ok(Self::Kipseli),
            130 => Ok(Self::Hadron),
            131 => Ok(Self::DenaliPropAmm),
            132 => Ok(Self::ZerofiWithSig {
                signature: Decode::decode(r)?,
            }),
            133 => Ok(Self::Native {
                quote_data: Decode::decode(r)?,
            }),
            134 => Ok(Self::HumidifiSwapRouter {
                router_id: Decode::decode(r)?,
                claimed_ms: Decode::decode(r)?,
                seed_rng: Decode::decode(r)?,
                token: Decode::decode(r)?,
                end_user: Decode::decode(r)?,
            }),
            135 => Ok(Self::Deriverse),
            136 => Ok(Self::MSwap),
            137 => Ok(Self::ByrealClmm3),
            138 => Ok(Self::JupiterLendAmm {
                oracle_accounts_count: Decode::decode(r)?,
            }),
            139 => Ok(Self::Flowdesk),
            140 => Ok(Self::TesseraV2),
            141 => Ok(Self::GatorSwap {
                tox_engaged: Decode::decode(r)?,
                ref_account_count: Decode::decode(r)?,
                seq: Decode::decode(r)?,
                signature: Decode::decode(r)?,
                has_fee_mint: Decode::decode(r)?,
            }),
            142 => Ok(Self::NativePamm),
            143 => Ok(Self::PumpfunBuyV3),
            144 => Ok(Self::PumpfunSellV3),
            145 => Ok(Self::PumpswapBuyV2),
            146 => Ok(Self::PumpswapSellV2),
            147 => Ok(Self::SendfunLaunchpad),
            148 => Ok(Self::SendfunDexAmm),
            149 => Ok(Self::Obsidian),
            150 => Ok(Self::PumpMultiHop {
                hop_count: Decode::decode(r)?,
            }),
            151 => Ok(Self::ObsidianV1),
            152 => Ok(Self::MeteoraDlmmPro),
            _ => Err(Error::UnknownVariant),
        }
    }
}
impl Dex {
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::SplTokenSwap => "SplTokenSwap",
            Self::StableSwap => "StableSwap",
            Self::Whirlpool => "Whirlpool",
            Self::MeteoraDynamicpool => "MeteoraDynamicpool",
            Self::GoonfiV2WithSig => "GoonfiV2WithSig",
            Self::RaydiumStableSwap => "RaydiumStableSwap",
            Self::RaydiumClmmSwap => "RaydiumClmmSwap",
            Self::AldrinExchangeV1 => "AldrinExchangeV1",
            Self::AldrinExchangeV2 => "AldrinExchangeV2",
            Self::LifinityV1 => "LifinityV1",
            Self::LifinityV2 => "LifinityV2",
            Self::RaydiumClmmSwapV2 => "RaydiumClmmSwapV2",
            Self::FluxBeam => "FluxBeam",
            Self::MeteoraDlmm => "MeteoraDlmm",
            Self::RaydiumCpmmSwap => "RaydiumCpmmSwap",
            Self::OpenBookV2 => "OpenBookV2",
            Self::WhirlpoolV2 => "WhirlpoolV2",
            Self::Phoenix => "Phoenix",
            Self::ObricV2 => "ObricV2",
            Self::SanctumAddLiq => "SanctumAddLiq",
            Self::SanctumRemoveLiq => "SanctumRemoveLiq",
            Self::SanctumNonWsolSwap => "SanctumNonWsolSwap",
            Self::SanctumWsolSwap => "SanctumWsolSwap",
            Self::PumpfunBuy { .. } => "PumpfunBuy",
            Self::PumpfunSell { .. } => "PumpfunSell",
            Self::StabbleSwap => "StabbleSwap",
            Self::SanctumRouter => "SanctumRouter",
            Self::MeteoraVaultDeposit => "MeteoraVaultDeposit",
            Self::MeteoraVaultWithdraw => "MeteoraVaultWithdraw",
            Self::Saros => "Saros",
            Self::MeteoraLst => "MeteoraLst",
            Self::Solfi => "Solfi",
            Self::QualiaSwap => "QualiaSwap",
            Self::Zerofi => "Zerofi",
            Self::PumpfunammBuy { .. } => "PumpfunammBuy",
            Self::PumpfunammSell { .. } => "PumpfunammSell",
            Self::Virtuals => "Virtuals",
            Self::VertigoBuy => "VertigoBuy",
            Self::VertigoSell => "VertigoSell",
            Self::PerpetualsAddLiq => "PerpetualsAddLiq",
            Self::PerpetualsRemoveLiq => "PerpetualsRemoveLiq",
            Self::PerpetualsSwap => "PerpetualsSwap",
            Self::RaydiumLaunchpad => "RaydiumLaunchpad",
            Self::LetsBonkFun => "LetsBonkFun",
            Self::Woofi => "Woofi",
            Self::MeteoraDbc => "MeteoraDbc",
            Self::MeteoraDlmmSwap2 => "MeteoraDlmmSwap2",
            Self::MeteoraDAMMV2 => "MeteoraDAMMV2",
            Self::Gavel => "Gavel",
            Self::BoopfunBuy => "BoopfunBuy",
            Self::BoopfunSell => "BoopfunSell",
            Self::MeteoraDbc2 => "MeteoraDbc2",
            Self::GooseFX => "GooseFX",
            Self::Dooar => "Dooar",
            Self::Numeraire => "Numeraire",
            Self::SaberDecimalWrapperDeposit => "SaberDecimalWrapperDeposit",
            Self::SaberDecimalWrapperWithdraw => "SaberDecimalWrapperWithdraw",
            Self::SarosDlmm => "SarosDlmm",
            Self::OneDexSwap => "OneDexSwap",
            Self::Manifest => "Manifest",
            Self::ByrealClmm => "ByrealClmm",
            Self::PancakeSwapV3Swap => "PancakeSwapV3Swap",
            Self::PancakeSwapV3SwapV2 => "PancakeSwapV3SwapV2",
            Self::Tessera => "Tessera",
            Self::SolRfq { .. } => "SolRfq",
            Self::Humidifi => "Humidifi",
            Self::HeavenBuy => "HeavenBuy",
            Self::HeavenSell => "HeavenSell",
            Self::SolfiV2 => "SolfiV2",
            Self::Goonfi => "Goonfi",
            Self::MoonitBuy => "MoonitBuy",
            Self::MoonitSell => "MoonitSell",
            Self::RaydiumSwapV2 => "RaydiumSwapV2",
            Self::Whalestreet => "Whalestreet",
            Self::SugarMoneyBuy { .. } => "SugarMoneyBuy",
            Self::SugarMoneySell { .. } => "SugarMoneySell",
            Self::MeteoraDAMMV2Swap2 => "MeteoraDAMMV2Swap2",
            Self::AlphaQ => "AlphaQ",
            Self::FutarchyAmm => "FutarchyAmm",
            Self::PumpfunBuyV2 => "PumpfunBuyV2",
            Self::PumpfunSellV2 => "PumpfunSellV2",
            Self::HumidifiSwap2 { .. } => "HumidifiSwap2",
            Self::Scorch { .. } => "Scorch",
            Self::JupiterLendDeposit => "JupiterLendDeposit",
            Self::JupiterLendRedeem => "JupiterLendRedeem",
            Self::TaurusFi => "TaurusFi",
            Self::BisonFi => "BisonFi",
            Self::GoonfiV2 => "GoonfiV2",
            Self::Quantum => "Quantum",
            Self::BoopfunBuy2 => "BoopfunBuy2",
            Self::BoopfunSell2 => "BoopfunSell2",
            Self::ByrealClmm2 => "ByrealClmm2",
            Self::Dooar2 => "Dooar2",
            Self::HeavenBuy2 => "HeavenBuy2",
            Self::HeavenSell2 => "HeavenSell2",
            Self::MoonitBuy2 => "MoonitBuy2",
            Self::MoonitSell2 => "MoonitSell2",
            Self::SaberDecimalWrapperDeposit2 => "SaberDecimalWrapperDeposit2",
            Self::SaberDecimalWrapperWithdraw2 => "SaberDecimalWrapperWithdraw2",
            Self::ByrealPropAmm => "ByrealPropAmm",
            Self::SanctumPrefundSwapViaStake { .. } => "SanctumPrefundSwapViaStake",
            Self::AbyssAmm => "AbyssAmm",
            Self::Aquifer => "Aquifer",
            Self::WhalestreetV2 { .. } => "WhalestreetV2",
            Self::SolfiV2WithSig { .. } => "SolfiV2WithSig",
            Self::FusionAmm => "FusionAmm",
            Self::ScaleAmmBuy => "ScaleAmmBuy",
            Self::ScaleAmmSell => "ScaleAmmSell",
            Self::ScaleVmmBuy => "ScaleVmmBuy",
            Self::ScaleVmmSell => "ScaleVmmSell",
            Self::PumpfunBuy3 => "PumpfunBuy3",
            Self::PumpfunSell3 => "PumpfunSell3",
            Self::PumpfunammBuy2 => "PumpfunammBuy2",
            Self::PumpfunammSell2 => "PumpfunammSell2",
            Self::Riptide => "Riptide",
            Self::ZerofiSwapV2 => "ZerofiSwapV2",
            Self::TaurusFiV2 => "TaurusFiV2",
            Self::SolRfqV2 { .. } => "SolRfqV2",
            Self::FluxMM { .. } => "FluxMM",
            Self::MeteoraDlmmSwap2Hook { .. } => "MeteoraDlmmSwap2Hook",
            Self::BisonFiWithSig { .. } => "BisonFiWithSig",
            Self::MeteoraDbcSwapWithHook { .. } => "MeteoraDbcSwapWithHook",
            Self::ZerofiSwapV4 => "ZerofiSwapV4",
            Self::Moonpay => "Moonpay",
            Self::BinaryFi => "BinaryFi",
            Self::Archer { .. } => "Archer",
            Self::DynamicRouteV1(..) => "DynamicRouteV1",
            Self::Flint => "Flint",
            Self::RaydiumStableSwapV2 => "RaydiumStableSwapV2",
            Self::Kipseli => "Kipseli",
            Self::Hadron => "Hadron",
            Self::DenaliPropAmm => "DenaliPropAmm",
            Self::ZerofiWithSig { .. } => "ZerofiWithSig",
            Self::Native { .. } => "Native",
            Self::HumidifiSwapRouter { .. } => "HumidifiSwapRouter",
            Self::Deriverse => "Deriverse",
            Self::MSwap => "MSwap",
            Self::ByrealClmm3 => "ByrealClmm3",
            Self::JupiterLendAmm { .. } => "JupiterLendAmm",
            Self::Flowdesk => "Flowdesk",
            Self::TesseraV2 => "TesseraV2",
            Self::GatorSwap { .. } => "GatorSwap",
            Self::NativePamm => "NativePamm",
            Self::PumpfunBuyV3 => "PumpfunBuyV3",
            Self::PumpfunSellV3 => "PumpfunSellV3",
            Self::PumpswapBuyV2 => "PumpswapBuyV2",
            Self::PumpswapSellV2 => "PumpswapSellV2",
            Self::SendfunLaunchpad => "SendfunLaunchpad",
            Self::SendfunDexAmm => "SendfunDexAmm",
            Self::Obsidian => "Obsidian",
            Self::PumpMultiHop { .. } => "PumpMultiHop",
            Self::ObsidianV1 => "ObsidianV1",
            Self::MeteoraDlmmPro => "MeteoraDlmmPro",
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DynamicCandidate {
    Manifest,
    Tessera,
    GoonfiV2,
    HumidifiSwap2 {
        swap_id: u64,
    },
    SolfiV2,
    Scorch {
        id: u128,
    },
    BisonFi,
    RaydiumSwapV2,
    RaydiumClmmSwapV2,
    WhirlpoolV2,
    BisonFiWithSig {
        unix_timestamp: u64,
        msg_amount_in: u64,
        expect_amount_out: u64,
        slippage: u16,
        user_request_slot: u64,
        signature: [u8; 64],
        recovery_id: u8,
    },
    Quantum,
    Zerofi,
    AlphaQ,
    FluxMM {
        swap_id: u64,
    },
    HumidifiSwapRouter {
        router_id: u64,
        claimed_ms: u64,
        seed_rng: [u8; 32],
        token: [u8; 16],
        end_user: [u8; 32],
    },
    ScorchV2 {
        id: u128,
    },
    TesseraV2,
    ZerofiWithSig {
        signature: [u8; 40],
    },
    Kipseli,
}
impl Decode for DynamicCandidate {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        match u8::decode(r)? {
            0 => Ok(Self::Manifest),
            1 => Ok(Self::Tessera),
            2 => Ok(Self::GoonfiV2),
            3 => Ok(Self::HumidifiSwap2 {
                swap_id: Decode::decode(r)?,
            }),
            4 => Ok(Self::SolfiV2),
            5 => Ok(Self::Scorch {
                id: Decode::decode(r)?,
            }),
            6 => Ok(Self::BisonFi),
            7 => Ok(Self::RaydiumSwapV2),
            8 => Ok(Self::RaydiumClmmSwapV2),
            9 => Ok(Self::WhirlpoolV2),
            10 => Ok(Self::BisonFiWithSig {
                unix_timestamp: Decode::decode(r)?,
                msg_amount_in: Decode::decode(r)?,
                expect_amount_out: Decode::decode(r)?,
                slippage: Decode::decode(r)?,
                user_request_slot: Decode::decode(r)?,
                signature: Decode::decode(r)?,
                recovery_id: Decode::decode(r)?,
            }),
            11 => Ok(Self::Quantum),
            12 => Ok(Self::Zerofi),
            13 => Ok(Self::AlphaQ),
            14 => Ok(Self::FluxMM {
                swap_id: Decode::decode(r)?,
            }),
            15 => Ok(Self::HumidifiSwapRouter {
                router_id: Decode::decode(r)?,
                claimed_ms: Decode::decode(r)?,
                seed_rng: Decode::decode(r)?,
                token: Decode::decode(r)?,
                end_user: Decode::decode(r)?,
            }),
            16 => Ok(Self::ScorchV2 {
                id: Decode::decode(r)?,
            }),
            17 => Ok(Self::TesseraV2),
            18 => Ok(Self::ZerofiWithSig {
                signature: Decode::decode(r)?,
            }),
            19 => Ok(Self::Kipseli),
            _ => Err(Error::UnknownVariant),
        }
    }
}
impl DynamicCandidate {
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Manifest => "Manifest",
            Self::Tessera => "Tessera",
            Self::GoonfiV2 => "GoonfiV2",
            Self::HumidifiSwap2 { .. } => "HumidifiSwap2",
            Self::SolfiV2 => "SolfiV2",
            Self::Scorch { .. } => "Scorch",
            Self::BisonFi => "BisonFi",
            Self::RaydiumSwapV2 => "RaydiumSwapV2",
            Self::RaydiumClmmSwapV2 => "RaydiumClmmSwapV2",
            Self::WhirlpoolV2 => "WhirlpoolV2",
            Self::BisonFiWithSig { .. } => "BisonFiWithSig",
            Self::Quantum => "Quantum",
            Self::Zerofi => "Zerofi",
            Self::AlphaQ => "AlphaQ",
            Self::FluxMM { .. } => "FluxMM",
            Self::HumidifiSwapRouter { .. } => "HumidifiSwapRouter",
            Self::ScorchV2 { .. } => "ScorchV2",
            Self::TesseraV2 => "TesseraV2",
            Self::ZerofiWithSig { .. } => "ZerofiWithSig",
            Self::Kipseli => "Kipseli",
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DynamicRouteSpec {
    pub candidates: Vec<DynamicCandidate>,
    pub mode: SelectionMode,
}
impl Decode for DynamicRouteSpec {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Self {
            candidates: Decode::decode(r)?,
            mode: Decode::decode(r)?,
        })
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
    pub accounts_type: AccountsType,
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
pub struct RfqLevel {
    pub base_atoms: u64,
    pub quote_atoms: u64,
}
impl Decode for RfqLevel {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Self {
            base_atoms: Decode::decode(r)?,
            quote_atoms: Decode::decode(r)?,
        })
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RfqSide {
    Bid,
    Ask,
}
impl Decode for RfqSide {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        match u8::decode(r)? {
            0 => Ok(Self::Bid),
            1 => Ok(Self::Ask),
            _ => Err(Error::UnknownVariant),
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Route {
    pub dex: Dex,
    pub weight: u16,
    pub index: u8,
}
impl Decode for Route {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Self {
            dex: Decode::decode(r)?,
            weight: Decode::decode(r)?,
            index: Decode::decode(r)?,
        })
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SelectionMode {
    Auto,
    Forced(u8),
    Hint(u8),
}
impl Decode for SelectionMode {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        match u8::decode(r)? {
            0 => Ok(Self::Auto),
            1 => Ok(Self::Forced(Decode::decode(r)?)),
            2 => Ok(Self::Hint(Decode::decode(r)?)),
            _ => Err(Error::UnknownVariant),
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SwapArgs {
    pub order_id: u64,
    pub amount_in: u64,
    pub expect_amount_out: u64,
    pub slippage: u16,
    pub routes: Vec<Route>,
}
impl Decode for SwapArgs {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Self {
            order_id: Decode::decode(r)?,
            amount_in: Decode::decode(r)?,
            expect_amount_out: Decode::decode(r)?,
            slippage: Decode::decode(r)?,
            routes: Decode::decode(r)?,
        })
    }
}
