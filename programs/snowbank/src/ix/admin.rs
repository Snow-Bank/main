use crate::{errors::SnowErr, state::*};
use anchor_lang::prelude::*;
use anchor_lang::solana_program::bpf_loader_upgradeable;
use anchor_spl::token::{Mint, Token};

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct GlobalArgs {
    pub treasury: Pubkey,
    pub max_supply: u64,
    pub presale_cap: u64,
    pub decimals: u8,
}

#[derive(Accounts)]
#[instruction(args: GlobalArgs)]
pub struct InitGlobal<'info> {
    #[account(init, payer = authority, space = 8 + Config::INIT_SPACE, seeds = [CONFIG_SEED], bump)]
    pub config: Account<'info, Config>,
    #[account(init, payer = authority, seeds = [MINT_SEED], bump,
        mint::decimals = args.decimals, mint::authority = config)]
    pub snow_mint: Account<'info, Mint>,
    /// Only the program's upgrade authority can initialize, so nobody can front-run it.
    #[account(seeds = [crate::ID.as_ref()], bump, seeds::program = bpf_loader_upgradeable::ID,
        constraint = program_data.upgrade_authority_address == Some(authority.key()) @ SnowErr::Unauthorized)]
    pub program_data: Account<'info, ProgramData>,
    #[account(mut)]
    pub authority: Signer<'info>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

pub fn init_global(ctx: Context<InitGlobal>, args: GlobalArgs) -> Result<()> {
    require!(args.presale_cap <= args.max_supply && args.decimals <= 9, SnowErr::BadParams);
    ctx.accounts.config.set_inner(Config {
        authority: ctx.accounts.authority.key(),
        treasury: args.treasury,
        snow_mint: ctx.accounts.snow_mint.key(),
        max_supply: args.max_supply,
        presale_cap: args.presale_cap,
        farm_reserved: 0,
        paused: false,
        bump: ctx.bumps.config,
    });
    Ok(())
}

#[derive(Accounts)]
pub struct Admin<'info> {
    #[account(mut, seeds = [CONFIG_SEED], bump = config.bump, has_one = authority @ SnowErr::Unauthorized)]
    pub config: Account<'info, Config>,
    pub authority: Signer<'info>,
}

pub fn set_paused(ctx: Context<Admin>, paused: bool) -> Result<()> {
    ctx.accounts.config.paused = paused;
    Ok(())
}

pub fn set_treasury(ctx: Context<Admin>, treasury: Pubkey) -> Result<()> {
    ctx.accounts.config.treasury = treasury;
    Ok(())
}

#[derive(Accounts)]
pub struct TransferAuthority<'info> {
    #[account(mut, seeds = [CONFIG_SEED], bump = config.bump, has_one = authority @ SnowErr::Unauthorized)]
    pub config: Account<'info, Config>,
    pub authority: Signer<'info>,
    /// Must sign too, so authority cannot be handed to a mistyped address.
    pub new_authority: Signer<'info>,
}

pub fn transfer_authority(ctx: Context<TransferAuthority>) -> Result<()> {
    ctx.accounts.config.authority = ctx.accounts.new_authority.key();
    Ok(())
}
