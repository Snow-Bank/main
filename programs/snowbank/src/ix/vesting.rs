use crate::{errors::SnowErr, math, state::*};
use anchor_lang::prelude::*;
use anchor_spl::associated_token::AssociatedToken;
use anchor_spl::token::{self, Mint, MintTo, Token, TokenAccount};

/// Shortest first-claim window the authority may set.
pub const MIN_CLAIM_WINDOW_SECS: i64 = 30 * 86_400;

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy)]
pub struct VestingTerms {
    pub upon_launch_bps: u16,
    pub interval_bps: u16,
    pub interval_secs: i64,
}

impl VestingTerms {
    pub fn check(&self) -> Result<()> {
        require!(
            self.upon_launch_bps > 0
                && self.upon_launch_bps <= 10_000
                && self.interval_bps > 0
                && self.interval_bps <= 10_000
                && self.interval_secs > 0,
            SnowErr::BadParams
        );
        Ok(())
    }
}

#[derive(Accounts)]
pub struct PresaleAdmin<'info> {
    #[account(seeds = [CONFIG_SEED], bump = config.bump, has_one = authority @ SnowErr::Unauthorized)]
    pub config: Account<'info, Config>,
    #[account(mut, seeds = [PRESALE_SEED], bump = presale.bump)]
    pub presale: Account<'info, Presale>,
    pub authority: Signer<'info>,
}

/// Terms can change only while nobody has bought under them.
pub fn configure(ctx: Context<PresaleAdmin>, terms: VestingTerms) -> Result<()> {
    terms.check()?;
    let p = &mut ctx.accounts.presale;
    require!(p.total_raised == 0, SnowErr::TermsLocked);
    p.upon_launch_bps = terms.upon_launch_bps;
    p.interval_bps = terms.interval_bps;
    p.interval_secs = terms.interval_secs;
    Ok(())
}

pub fn begin(ctx: Context<PresaleAdmin>, claim_window_secs: i64) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    let p = &mut ctx.accounts.presale;
    require!(p.vesting_start_ts == 0, SnowErr::TermsLocked);
    require!(now >= p.end_ts || p.total_raised == p.hard_cap, SnowErr::TooEarly);
    require!(claim_window_secs >= MIN_CLAIM_WINDOW_SECS, SnowErr::BadParams);
    p.vesting_start_ts = now;
    p.claim_deadline = now.checked_add(claim_window_secs).ok_or(SnowErr::MathOverflow)?;
    Ok(())
}

#[derive(Accounts)]
pub struct Claim<'info> {
    #[account(seeds = [CONFIG_SEED], bump = config.bump, has_one = snow_mint)]
    pub config: Account<'info, Config>,
    #[account(seeds = [PRESALE_SEED], bump = presale.bump)]
    pub presale: Account<'info, Presale>,
    #[account(mut, seeds = [GRANT_SEED, user.key().as_ref()], bump)]
    pub grant: Account<'info, Grant>,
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

pub fn claim(ctx: Context<Claim>) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    let p = &ctx.accounts.presale;
    require!(p.vesting_start_ts > 0, SnowErr::NotVesting);
    let g = &mut ctx.accounts.grant;
    require!(!g.forfeited && (g.claimed > 0 || now <= p.claim_deadline), SnowErr::AfterDeadline);
    let due = math::unlocked(g.total, p.upon_launch_bps, p.interval_bps, p.interval_secs, p.vesting_start_ts, now)
        .saturating_sub(g.claimed);
    require!(due > 0, SnowErr::NothingToClaim);
    g.claimed += due;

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

#[derive(Accounts)]
pub struct ForfeitUnclaimed<'info> {
    #[account(seeds = [CONFIG_SEED], bump = config.bump, has_one = authority @ SnowErr::Unauthorized)]
    pub config: Account<'info, Config>,
    #[account(seeds = [PRESALE_SEED], bump = presale.bump)]
    pub presale: Account<'info, Presale>,
    #[account(mut, seeds = [GRANT_SEED, grant.user.as_ref()], bump)]
    pub grant: Account<'info, Grant>,
    pub authority: Signer<'info>,
}

/// Marks a grant that never made its first claim inside the window.
pub fn forfeit_unclaimed(ctx: Context<ForfeitUnclaimed>) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    let p = &ctx.accounts.presale;
    let g = &mut ctx.accounts.grant;
    require!(
        p.vesting_start_ts > 0 && now > p.claim_deadline && g.claimed == 0 && !g.forfeited,
        SnowErr::CannotForfeit
    );
    g.forfeited = true;
    Ok(())
}
