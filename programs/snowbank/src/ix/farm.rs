use crate::{errors::SnowErr, math, state::*};
use anchor_lang::prelude::*;
use anchor_spl::associated_token::AssociatedToken;
use anchor_spl::token::{self, Mint, MintTo, Token, TokenAccount, Transfer};

pub const MAX_DEPOSIT_FEE_BPS: u16 = 1_000;

/// Accrues a pool up to now. Rewards are reserved against the farm bucket here, so whatever
/// a staker sees as pending can always be minted. Time with nothing staked emits nothing.
fn update(config: &mut Config, pool: &mut Pool, now: i64) -> Result<()> {
    if now <= pool.last_reward_ts {
        return Ok(());
    }
    if pool.total_staked > 0 && pool.emission_per_sec > 0 {
        let left = (config.max_supply - config.presale_cap) - config.farm_reserved;
        let elapsed = (now - pool.last_reward_ts) as u128;
        let reward = elapsed.saturating_mul(pool.emission_per_sec as u128).min(left as u128) as u64;
        config.farm_reserved += reward;
        pool.acc_reward_per_share += reward as u128 * math::ACC_PRECISION / pool.total_staked as u128;
    }
    pool.last_reward_ts = now;
    Ok(())
}

fn settle(pos: &mut Position, acc: u128) -> Result<()> {
    let due = math::share_value(pos.amount, acc).saturating_sub(pos.reward_debt);
    pos.owed = pos.owed.checked_add(u64::try_from(due).map_err(|_| SnowErr::MathOverflow)?).ok_or(SnowErr::MathOverflow)?;
    pos.reward_debt = math::share_value(pos.amount, acc);
    Ok(())
}

#[derive(Accounts)]
pub struct AddPool<'info> {
    #[account(seeds = [CONFIG_SEED], bump = config.bump, has_one = authority @ SnowErr::Unauthorized)]
    pub config: Account<'info, Config>,
    pub stake_mint: Account<'info, Mint>,
    #[account(init, payer = authority, space = 8 + Pool::INIT_SPACE,
        seeds = [POOL_SEED, stake_mint.key().as_ref()], bump)]
    pub pool: Account<'info, Pool>,
    #[account(init, payer = authority, seeds = [STAKE_SEED, pool.key().as_ref()], bump,
        token::mint = stake_mint, token::authority = config)]
    pub stake_vault: Account<'info, TokenAccount>,
    #[account(mut)]
    pub authority: Signer<'info>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

pub fn add_pool(ctx: Context<AddPool>, deposit_fee_bps: u16) -> Result<()> {
    require!(deposit_fee_bps <= MAX_DEPOSIT_FEE_BPS, SnowErr::BadParams);
    ctx.accounts.pool.set_inner(Pool {
        stake_mint: ctx.accounts.stake_mint.key(),
        deposit_fee_bps,
        emission_per_sec: 0,
        acc_reward_per_share: 0,
        last_reward_ts: Clock::get()?.unix_timestamp,
        total_staked: 0,
        bump: ctx.bumps.pool,
    });
    Ok(())
}

#[derive(Accounts)]
pub struct PoolAdmin<'info> {
    #[account(mut, seeds = [CONFIG_SEED], bump = config.bump, has_one = authority @ SnowErr::Unauthorized)]
    pub config: Account<'info, Config>,
    #[account(mut, seeds = [POOL_SEED, pool.stake_mint.as_ref()], bump = pool.bump)]
    pub pool: Account<'info, Pool>,
    pub authority: Signer<'info>,
}

pub fn set_emission(ctx: Context<PoolAdmin>, per_sec: u64) -> Result<()> {
    // Settle at the old rate first.
    update(&mut ctx.accounts.config, &mut ctx.accounts.pool, Clock::get()?.unix_timestamp)?;
    ctx.accounts.pool.emission_per_sec = per_sec;
    Ok(())
}

pub fn set_deposit_fee(ctx: Context<PoolAdmin>, bps: u16) -> Result<()> {
    require!(bps <= MAX_DEPOSIT_FEE_BPS, SnowErr::BadParams);
    ctx.accounts.pool.deposit_fee_bps = bps;
    Ok(())
}

#[derive(Accounts)]
pub struct Deposit<'info> {
    #[account(mut, seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,
    #[account(mut, seeds = [POOL_SEED, pool.stake_mint.as_ref()], bump = pool.bump)]
    pub pool: Account<'info, Pool>,
    #[account(mut, seeds = [STAKE_SEED, pool.key().as_ref()], bump)]
    pub stake_vault: Account<'info, TokenAccount>,
    #[account(init_if_needed, payer = user, space = 8 + Position::INIT_SPACE,
        seeds = [POSITION_SEED, pool.key().as_ref(), user.key().as_ref()], bump)]
    pub position: Account<'info, Position>,
    #[account(mut, token::mint = pool.stake_mint, token::authority = user)]
    pub user_stake: Account<'info, TokenAccount>,
    #[account(mut, token::mint = pool.stake_mint, token::authority = config.treasury)]
    pub treasury_stake: Account<'info, TokenAccount>,
    #[account(mut)]
    pub user: Signer<'info>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

pub fn deposit(ctx: Context<Deposit>, amount: u64) -> Result<()> {
    require!(!ctx.accounts.config.paused, SnowErr::Paused);
    require!(amount > 0, SnowErr::BadAmount);
    update(&mut ctx.accounts.config, &mut ctx.accounts.pool, Clock::get()?.unix_timestamp)?;

    let fee = math::bps_of(amount, ctx.accounts.pool.deposit_fee_bps);
    let net = amount - fee;
    for (to, value) in [(&ctx.accounts.treasury_stake, fee), (&ctx.accounts.stake_vault, net)] {
        if value == 0 {
            continue;
        }
        token::transfer(
            CpiContext::new(
                ctx.accounts.token_program.to_account_info(),
                Transfer {
                    from: ctx.accounts.user_stake.to_account_info(),
                    to: to.to_account_info(),
                    authority: ctx.accounts.user.to_account_info(),
                },
            ),
            value,
        )?;
    }

    let acc = ctx.accounts.pool.acc_reward_per_share;
    let pos = &mut ctx.accounts.position;
    pos.owner = ctx.accounts.user.key();
    pos.pool = ctx.accounts.pool.key();
    settle(pos, acc)?;
    pos.amount = pos.amount.checked_add(net).ok_or(SnowErr::MathOverflow)?;
    pos.reward_debt = math::share_value(pos.amount, acc);
    ctx.accounts.pool.total_staked =
        ctx.accounts.pool.total_staked.checked_add(net).ok_or(SnowErr::MathOverflow)?;
    Ok(())
}

#[derive(Accounts)]
pub struct Withdraw<'info> {
    #[account(mut, seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,
    #[account(mut, seeds = [POOL_SEED, pool.stake_mint.as_ref()], bump = pool.bump)]
    pub pool: Account<'info, Pool>,
    #[account(mut, seeds = [STAKE_SEED, pool.key().as_ref()], bump)]
    pub stake_vault: Account<'info, TokenAccount>,
    #[account(mut, seeds = [POSITION_SEED, pool.key().as_ref(), user.key().as_ref()], bump)]
    pub position: Account<'info, Position>,
    #[account(mut, token::mint = pool.stake_mint, token::authority = user)]
    pub user_stake: Account<'info, TokenAccount>,
    pub user: Signer<'info>,
    pub token_program: Program<'info, Token>,
}

/// Never pausable and never mints: principal is always retrievable.
pub fn withdraw(ctx: Context<Withdraw>, amount: u64) -> Result<()> {
    require!(amount > 0 && amount <= ctx.accounts.position.amount, SnowErr::BadAmount);
    update(&mut ctx.accounts.config, &mut ctx.accounts.pool, Clock::get()?.unix_timestamp)?;
    let acc = ctx.accounts.pool.acc_reward_per_share;
    let pos = &mut ctx.accounts.position;
    settle(pos, acc)?;
    pos.amount -= amount;
    pos.reward_debt = math::share_value(pos.amount, acc);
    ctx.accounts.pool.total_staked -= amount;

    let seeds: &[&[u8]] = &[CONFIG_SEED, &[ctx.accounts.config.bump]];
    token::transfer(
        CpiContext::new_with_signer(
            ctx.accounts.token_program.to_account_info(),
            Transfer {
                from: ctx.accounts.stake_vault.to_account_info(),
                to: ctx.accounts.user_stake.to_account_info(),
                authority: ctx.accounts.config.to_account_info(),
            },
            &[seeds],
        ),
        amount,
    )
}

#[derive(Accounts)]
pub struct Harvest<'info> {
    #[account(mut, seeds = [CONFIG_SEED], bump = config.bump, has_one = snow_mint)]
    pub config: Account<'info, Config>,
    #[account(mut, seeds = [POOL_SEED, pool.stake_mint.as_ref()], bump = pool.bump)]
    pub pool: Account<'info, Pool>,
    #[account(mut, seeds = [POSITION_SEED, pool.key().as_ref(), user.key().as_ref()], bump)]
    pub position: Account<'info, Position>,
    #[account(mut)]
    pub snow_mint: Account<'info, Mint>,
    #[account(init_if_needed, payer = user, associated_token::mint = snow_mint, associated_token::authority = user)]
    pub user_snow: Account<'info, TokenAccount>,
    #[account(mut)]
    pub user: Signer<'info>,
    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

pub fn harvest(ctx: Context<Harvest>) -> Result<()> {
    update(&mut ctx.accounts.config, &mut ctx.accounts.pool, Clock::get()?.unix_timestamp)?;
    let acc = ctx.accounts.pool.acc_reward_per_share;
    settle(&mut ctx.accounts.position, acc)?;
    let due = ctx.accounts.position.owed;
    require!(due > 0, SnowErr::NothingToClaim);
    ctx.accounts.position.owed = 0;

    let seeds: &[&[u8]] = &[CONFIG_SEED, &[ctx.accounts.config.bump]];
    token::mint_to(
        CpiContext::new_with_signer(
            ctx.accounts.token_program.to_account_info(),
            MintTo {
                mint: ctx.accounts.snow_mint.to_account_info(),
                to: ctx.accounts.user_snow.to_account_info(),
                authority: ctx.accounts.config.to_account_info(),
            },
            &[seeds],
        ),
        due,
    )
}
