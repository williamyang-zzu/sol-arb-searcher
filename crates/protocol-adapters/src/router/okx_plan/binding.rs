//! Account-cursor binding for one evidenced topology; never scan for pool-like keys.
use super::{Error, Plan};
use crate::{meteora, pump, token};
use arb_contracts::Address;
use solana_pubkey::Pubkey;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BoundPredecessor {
    pub user: Address,
    pub authority: Address,
    pub kipseli_pool: Address,
    pub zerofi_market: Address,
    pub pump_pool: Address,
    pub dlmm_pair: Address,
}

/// Bind protocol boundaries only after the complete typed plan is accepted.
/// This proves roles, not the content/freshness of their future account cohort.
/// # Errors
/// Unknown layouts, mismatched programs, routing accounts and repeated pools reject.
/// # Panics
/// Only an invalid compile-time protocol address can panic.
#[allow(clippy::too_many_lines)] // Keep cursor-derived protocol boundaries adjacent.
pub fn predecessor(plan: &Plan, a: &[Address]) -> Result<BoundPredecessor, Error> {
    plan.predecessor_buy()?;
    if a.len() != 83 {
        return Err(Error::Accounts);
    }
    let address = |s: &str| s.parse::<Address>().expect("fixed protocol address");
    let system = address("11111111111111111111111111111111");
    let wsol = address("So11111111111111111111111111111111111111112");
    let usdc = address("EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v");
    let router = address("proVF4pMXVaYqmy4NjniPh4pqKNfMmsihgd4wdkCX3u");
    let program = Pubkey::new_from_array(router.to_bytes());
    let authority = Address::new(
        Pubkey::find_program_address(&[b"okx_sa"], &program)
            .0
            .to_bytes(),
    );
    let event = Address::new(
        Pubkey::find_program_address(&[b"__event_authority"], &program)
            .0
            .to_bytes(),
    );
    let legacy = token::legacy_program_id();
    let token2022 = token::token_2022_program_id();
    let sysvar = address("Sysvar1nstructions1111111111111111111111111");
    if a[3] != usdc
        || a[4] == usdc
        || a[4] == wsol
        || [a[6], a[15]] != [router; 2]
        || a[7] != authority
        || a[14] != event
        || a[10] != legacy
        || a[11] != token2022
        || a[12] != address("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL")
        || a[13] != system
        || a[16] != address("3TK9D8aoBFYjYZtKCjciPrVrRStsnvo7KmpcJqDavpaU")
        || [
            a[17], a[18], a[19], a[23], a[24], a[25], a[26], a[27], a[31],
        ] != [
            authority, a[8], a[35], wsol, usdc, legacy, system, a[0], sysvar,
        ]
        || a[32] != address("ZERor4xhbUycZ6gb9ntrhqscUcZmAbQDjEAtCf4hbZY")
        || [a[33], a[34], a[35], a[42], a[43], a[44], a[45], a[46]]
            != [authority, a[8], a[19], legacy, wsol, legacy, usdc, sysvar]
        || a[47] != pump::program_id()
        || [a[48], a[49], a[50], a[53], a[54], a[57], a[58], a[59]]
            != [
                authority, a[19], a[9], a[4], wsol, token2022, legacy, system,
            ]
        || a[63]
            != Address::new(
                Pubkey::find_program_address(
                    &[b"__event_authority"],
                    &Pubkey::new_from_array(pump::program_id().to_bytes()),
                )
                .0
                .to_bytes(),
            )
        || a[64] != meteora::program_id()
        || [
            a[65], a[66], a[67], a[69], a[72], a[73], a[75], a[76], a[77], a[82],
        ] != [
            authority,
            a[19],
            a[9],
            meteora::program_id(),
            a[4],
            wsol,
            meteora::program_id(),
            token2022,
            legacy,
            system,
        ]
        || a[78] != address("MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr")
        || a[79] != address("D1ZN9Wj1fRSUQfCjhvnu1hqDMT7hzjzBBpi12nVniYD6")
    {
        return Err(Error::Accounts);
    }
    let pools = [a[20], a[36], a[51], a[68]];
    if pools
        .iter()
        .enumerate()
        .any(|(i, p)| pools[..i].contains(p))
    {
        return Err(Error::Accounts);
    }
    Ok(BoundPredecessor {
        user: a[0],
        authority,
        kipseli_pool: a[20],
        zerofi_market: a[36],
        pump_pool: a[51],
        dlmm_pair: a[68],
    })
}
