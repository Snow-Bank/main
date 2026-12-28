use anchor_lang::prelude::*;

pub const CONFIG_SEED: &[u8] = b"config";
pub const MINT_SEED: &[u8] = b"snow";
pub const PRESALE_SEED: &[u8] = b"presale";
pub const VAULT_SEED: &[u8] = b"vault";
pub const GRANT_SEED: &[u8] = b"grant";
pub const REFERRAL_SEED: &[u8] = b"referral";
pub const POOL_SEED: &[u8] = b"pool";
pub const STAKE_SEED: &[u8] = b"stake";
pub const POSITION_SEED: &[u8] = b"position";

#[account]
#[derive(InitSpace)]
pub struct Config {
    pub authority: Pubkey,
    pub treasury: Pubkey,
    pub snow_mint: Pubkey,
    pub max_supply: u64,
    /// Part of `max_supply` reserved for presale buyers. The farm gets the rest.
    pub presale_cap: u64,
    /// Farm rewards accrued so far (promised to stakers, minted on harvest).
    pub farm_reserved: u64,
    pub paused: bool,
    pub bump: u8,
}

#[account]
#[derive(InitSpace)]
pub struct Presale {
    pub start_ts: i64,
    pub end_ts: i64,
    pub base_tokens_per_sol: u64,
    pub step_lamports: u64,
    pub step_percent_bps: u16,
    pub referral_bps: u16,
    pub min_buy: u64,
    pub wallet_cap: u64,
    pub hard_cap: u64,
    pub total_raised: u64,
    pub total_sold: u64,
    /// Referral lamports owed and not yet claimed.
    pub liabilities: u64,
    pub upon_launch_bps: u16,
    pub interval_bps: u16,
    pub interval_secs: i64,
    /// 0 until vesting begins.
    pub vesting_start_ts: i64,
    pub claim_deadline: i64,
    pub bump: u8,
    pub vault_bump: u8,
}

#[account]
#[derive(InitSpace)]
pub struct Grant {
    pub user: Pubkey,
    pub referrer: Pubkey,
    pub paid_lamports: u64,
    pub total: u64,
    pub claimed: u64,
    pub forfeited: bool,
}

#[account]
#[derive(InitSpace)]
pub struct Referral {
    pub referrer: Pubkey,
    pub earned: u64,
    pub claimed: u64,
}

#[account]
#[derive(InitSpace)]
pub struct Pool {
    pub stake_mint: Pubkey,
    pub deposit_fee_bps: u16,
    pub emission_per_sec: u64,
    pub acc_reward_per_share: u128,
    pub last_reward_ts: i64,
    pub total_staked: u64,
    pub bump: u8,
}

#[account]
#[derive(InitSpace)]
pub struct Position {
    pub owner: Pubkey,
    pub pool: Pubkey,
    pub amount: u64,
    pub reward_debt: u128,
    /// Settled rewards not yet minted.
    pub owed: u64,
}
