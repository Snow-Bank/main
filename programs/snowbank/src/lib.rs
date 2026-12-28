//! Snowbank: SOL presale with a stepped price, vested SNOW claims, SOL referrals and a
//! stake-to-earn farm. UNAUDITED: do not deploy to mainnet without an audit.
//!
//! Invariants the program is built around:
//! - SNOW's mint authority is the config PDA. The only mint paths are a vested `claim`
//!   and a farm `harvest`, each drawing from its own bucket under `max_supply`.
//! - `withdraw` never mints and cannot be paused.
//! - Referral SOL owed (`liabilities`) can never be withdrawn by the authority.
#![allow(unexpected_cfgs)]
use anchor_lang::prelude::*;

pub mod errors;
pub mod ix;
pub mod math;
pub mod state;

pub use ix::*;

declare_id!("EXLdboEBFeVjiHZCZTNJUtofxWVG39CUenN6gom43yrU");

#[program]
pub mod snowbank {
    use super::*;

    pub fn init_global(ctx: Context<InitGlobal>, args: GlobalArgs) -> Result<()> {
        ix::admin::init_global(ctx, args)
    }
    pub fn set_paused(ctx: Context<Admin>, paused: bool) -> Result<()> {
        ix::admin::set_paused(ctx, paused)
    }
    pub fn set_treasury(ctx: Context<Admin>, treasury: Pubkey) -> Result<()> {
        ix::admin::set_treasury(ctx, treasury)
    }
    pub fn transfer_authority(ctx: Context<TransferAuthority>) -> Result<()> {
        ix::admin::transfer_authority(ctx)
    }

    pub fn init_presale(ctx: Context<InitPresale>, args: PresaleArgs) -> Result<()> {
        ix::presale::init(ctx, args)
    }
    pub fn presale_buy(ctx: Context<Buy>, lamports_in: u64, min_tokens: u64, referrer: Option<Pubkey>) -> Result<()> {
        ix::presale::buy(ctx, lamports_in, min_tokens, referrer)
    }
    pub fn presale_claim_referral(ctx: Context<ClaimReferral>) -> Result<()> {
        ix::presale::claim_referral(ctx)
    }
    pub fn presale_withdraw_free(ctx: Context<WithdrawFree>) -> Result<()> {
        ix::presale::withdraw_free(ctx)
    }

    pub fn vesting_configure(ctx: Context<PresaleAdmin>, terms: VestingTerms) -> Result<()> {
        ix::vesting::configure(ctx, terms)
    }
    pub fn vesting_begin(ctx: Context<PresaleAdmin>, claim_window_secs: i64) -> Result<()> {
        ix::vesting::begin(ctx, claim_window_secs)
    }
    pub fn vesting_claim(ctx: Context<Claim>) -> Result<()> {
        ix::vesting::claim(ctx)
    }
    pub fn vesting_forfeit_unclaimed(ctx: Context<ForfeitUnclaimed>) -> Result<()> {
        ix::vesting::forfeit_unclaimed(ctx)
    }

    pub fn add_pool(ctx: Context<AddPool>, deposit_fee_bps: u16) -> Result<()> {
        ix::farm::add_pool(ctx, deposit_fee_bps)
    }
    pub fn set_emission(ctx: Context<PoolAdmin>, per_sec: u64) -> Result<()> {
        ix::farm::set_emission(ctx, per_sec)
    }
    pub fn set_deposit_fee(ctx: Context<PoolAdmin>, bps: u16) -> Result<()> {
        ix::farm::set_deposit_fee(ctx, bps)
    }
    pub fn deposit(ctx: Context<Deposit>, amount: u64) -> Result<()> {
        ix::farm::deposit(ctx, amount)
    }
    pub fn withdraw(ctx: Context<Withdraw>, amount: u64) -> Result<()> {
        ix::farm::withdraw(ctx, amount)
    }
    pub fn harvest(ctx: Context<Harvest>) -> Result<()> {
        ix::farm::harvest(ctx)
    }
}
