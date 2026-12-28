use crate::{errors::SnowErr, math, state::*};
use anchor_lang::prelude::*;
use anchor_lang::system_program::{self, Transfer};

pub const MAX_REFERRAL_BPS: u16 = 1_000;

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct PresaleArgs {
    pub start_ts: i64,
    pub end_ts: i64,
    pub base_tokens_per_sol: u64,
    pub step_lamports: u64,
    pub step_percent_bps: u16,
    pub referral_bps: u16,
    pub min_buy: u64,
    pub wallet_cap: u64,
    pub hard_cap: u64,
    pub terms: super::VestingTerms,
}

#[derive(Accounts)]
pub struct InitPresale<'info> {
    #[account(seeds = [CONFIG_SEED], bump = config.bump, has_one = authority @ SnowErr::Unauthorized)]
    pub config: Account<'info, Config>,
    #[account(init, payer = authority, space = 8 + Presale::INIT_SPACE, seeds = [PRESALE_SEED], bump)]
    pub presale: Account<'info, Presale>,
    #[account(mut, seeds = [VAULT_SEED], bump)]
    pub vault: SystemAccount<'info>,
    #[account(mut)]
    pub authority: Signer<'info>,
    pub system_program: Program<'info, System>,
}

pub fn init(ctx: Context<InitPresale>, a: PresaleArgs) -> Result<()> {
    require!(
        a.end_ts > a.start_ts
            && a.base_tokens_per_sol > 0
            && a.step_lamports > 0
            && a.hard_cap > 0
            && a.hard_cap.div_ceil(a.step_lamports) <= math::MAX_STEPS
            && a.referral_bps <= MAX_REFERRAL_BPS
            && a.min_buy > 0
            && a.min_buy <= a.wallet_cap,
        SnowErr::BadParams
    );
    a.terms.check()?;
    // The whole hard cap must fit inside the presale bucket.
    let max_sold = math::tokens_for(a.base_tokens_per_sol, a.step_lamports, a.step_percent_bps, 0, a.hard_cap)
        .ok_or(SnowErr::MathOverflow)?;
    require!(max_sold <= ctx.accounts.config.presale_cap, SnowErr::BadParams);

    ctx.accounts.presale.set_inner(Presale {
        start_ts: a.start_ts,
        end_ts: a.end_ts,
        base_tokens_per_sol: a.base_tokens_per_sol,
        step_lamports: a.step_lamports,
        step_percent_bps: a.step_percent_bps,
        referral_bps: a.referral_bps,
        min_buy: a.min_buy,
        wallet_cap: a.wallet_cap,
        hard_cap: a.hard_cap,
        total_raised: 0,
        total_sold: 0,
        liabilities: 0,
        upon_launch_bps: a.terms.upon_launch_bps,
        interval_bps: a.terms.interval_bps,
        interval_secs: a.terms.interval_secs,
        vesting_start_ts: 0,
        claim_deadline: 0,
        bump: ctx.bumps.presale,
        vault_bump: ctx.bumps.vault,
    });

    // Keep the vault rent exempt for good, so claims and withdrawals can't strand it.
    let rent = Rent::get()?.minimum_balance(0).saturating_sub(ctx.accounts.vault.lamports());
    if rent > 0 {
        system_program::transfer(
            CpiContext::new(
                ctx.accounts.system_program.to_account_info(),
                Transfer { from: ctx.accounts.authority.to_account_info(), to: ctx.accounts.vault.to_account_info() },
            ),
            rent,
        )?;
    }
    Ok(())
}

#[derive(Accounts)]
#[instruction(lamports_in: u64, min_tokens: u64, referrer: Option<Pubkey>)]
pub struct Buy<'info> {
    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,
    #[account(mut, seeds = [PRESALE_SEED], bump = presale.bump)]
    pub presale: Account<'info, Presale>,
    #[account(mut, seeds = [VAULT_SEED], bump = presale.vault_bump)]
    pub vault: SystemAccount<'info>,
    #[account(init_if_needed, payer = buyer, space = 8 + Grant::INIT_SPACE,
        seeds = [GRANT_SEED, buyer.key().as_ref()], bump)]
    pub grant: Account<'info, Grant>,
    #[account(init_if_needed, payer = buyer, space = 8 + Referral::INIT_SPACE,
        seeds = [REFERRAL_SEED, referrer.unwrap_or_default().as_ref()], bump)]
    pub referral: Option<Account<'info, Referral>>,
    #[account(mut)]
    pub buyer: Signer<'info>,
    pub system_program: Program<'info, System>,
}

pub fn buy(ctx: Context<Buy>, lamports_in: u64, min_tokens: u64, referrer: Option<Pubkey>) -> Result<()> {
    require!(!ctx.accounts.config.paused, SnowErr::Paused);
    let now = Clock::get()?.unix_timestamp;
    let buyer = ctx.accounts.buyer.key();
    let p = &mut ctx.accounts.presale;
    require!(now >= p.start_ts && now < p.end_ts && p.vesting_start_ts == 0, SnowErr::SaleClosed);
    require!(lamports_in >= p.min_buy, SnowErr::BelowMinimum);
    let raised = p.total_raised.checked_add(lamports_in).ok_or(SnowErr::MathOverflow)?;
    require!(raised <= p.hard_cap, SnowErr::HardCap);

    let tokens = math::tokens_for(p.base_tokens_per_sol, p.step_lamports, p.step_percent_bps, p.total_raised, lamports_in)
        .ok_or(SnowErr::MathOverflow)?;
    require!(tokens > 0 && tokens >= min_tokens, SnowErr::Slippage);

    let g = &mut ctx.accounts.grant;
    let first = g.user == Pubkey::default();
    if first {
        g.user = buyer;
        g.referrer = referrer.unwrap_or_default();
    }
    // The referrer is fixed by the first buy.
    require!(g.referrer == referrer.unwrap_or_default(), SnowErr::BadReferrer);
    g.paid_lamports = g.paid_lamports.checked_add(lamports_in).ok_or(SnowErr::MathOverflow)?;
    require!(g.paid_lamports <= p.wallet_cap, SnowErr::WalletCap);
    g.total = g.total.checked_add(tokens).ok_or(SnowErr::MathOverflow)?;

    match (referrer, ctx.accounts.referral.as_mut()) {
        (Some(r), Some(record)) => {
            require!(r != buyer && r != Pubkey::default(), SnowErr::BadReferrer);
            let reward = math::bps_of(lamports_in, p.referral_bps);
            record.referrer = r;
            record.earned = record.earned.checked_add(reward).ok_or(SnowErr::MathOverflow)?;
            p.liabilities = p.liabilities.checked_add(reward).ok_or(SnowErr::MathOverflow)?;
        }
        (None, None) => {}
        _ => return err!(SnowErr::BadReferrer),
    }

    p.total_raised = raised;
    p.total_sold = p.total_sold.checked_add(tokens).ok_or(SnowErr::MathOverflow)?;
    system_program::transfer(
        CpiContext::new(
            ctx.accounts.system_program.to_account_info(),
            Transfer { from: ctx.accounts.buyer.to_account_info(), to: ctx.accounts.vault.to_account_info() },
        ),
        lamports_in,
    )
}

#[derive(Accounts)]
pub struct ClaimReferral<'info> {
    #[account(mut, seeds = [PRESALE_SEED], bump = presale.bump)]
    pub presale: Account<'info, Presale>,
    #[account(mut, seeds = [VAULT_SEED], bump = presale.vault_bump)]
    pub vault: SystemAccount<'info>,
    #[account(mut, seeds = [REFERRAL_SEED, claimer.key().as_ref()], bump)]
    pub referral: Account<'info, Referral>,
    #[account(mut)]
    pub claimer: Signer<'info>,
    pub system_program: Program<'info, System>,
}

pub fn claim_referral(ctx: Context<ClaimReferral>) -> Result<()> {
    let due = ctx.accounts.referral.earned - ctx.accounts.referral.claimed;
    require!(due > 0, SnowErr::NothingToClaim);
    ctx.accounts.referral.claimed = ctx.accounts.referral.earned;
    ctx.accounts.presale.liabilities -= due;
    pay_from_vault(
        &ctx.accounts.vault,
        ctx.accounts.claimer.to_account_info(),
        &ctx.accounts.system_program,
        ctx.accounts.presale.vault_bump,
        due,
    )
}

#[derive(Accounts)]
pub struct WithdrawFree<'info> {
    #[account(seeds = [CONFIG_SEED], bump = config.bump,
        has_one = authority @ SnowErr::Unauthorized, has_one = treasury @ SnowErr::Unauthorized)]
    pub config: Account<'info, Config>,
    #[account(seeds = [PRESALE_SEED], bump = presale.bump)]
    pub presale: Account<'info, Presale>,
    #[account(mut, seeds = [VAULT_SEED], bump = presale.vault_bump)]
    pub vault: SystemAccount<'info>,
    #[account(mut)]
    pub treasury: SystemAccount<'info>,
    pub authority: Signer<'info>,
    pub system_program: Program<'info, System>,
}

pub fn withdraw_free(ctx: Context<WithdrawFree>) -> Result<()> {
    let reserved = ctx.accounts.presale.liabilities + Rent::get()?.minimum_balance(0);
    let free = ctx.accounts.vault.lamports().saturating_sub(reserved);
    require!(free > 0, SnowErr::NothingToClaim);
    pay_from_vault(
        &ctx.accounts.vault,
        ctx.accounts.treasury.to_account_info(),
        &ctx.accounts.system_program,
        ctx.accounts.presale.vault_bump,
        free,
    )
}

fn pay_from_vault<'info>(
    vault: &SystemAccount<'info>,
    to: AccountInfo<'info>,
    system: &Program<'info, System>,
    bump: u8,
    amount: u64,
) -> Result<()> {
    let seeds: &[&[u8]] = &[VAULT_SEED, &[bump]];
    system_program::transfer(
        CpiContext::new_with_signer(system.to_account_info(), Transfer { from: vault.to_account_info(), to }, &[seeds]),
        amount,
    )
}
