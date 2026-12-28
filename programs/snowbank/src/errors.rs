use anchor_lang::prelude::*;

#[error_code]
pub enum SnowErr {
    #[msg("Operation is paused")]
    Paused,
    #[msg("Unauthorized")]
    Unauthorized,
    #[msg("Invalid parameters")]
    BadParams,
    #[msg("Math overflow")]
    MathOverflow,
    #[msg("The presale is not open")]
    SaleClosed,
    #[msg("Amount is below the minimum buy")]
    BelowMinimum,
    #[msg("That would exceed the hard cap")]
    HardCap,
    #[msg("That would exceed your wallet cap")]
    WalletCap,
    #[msg("Price moved past your limit")]
    Slippage,
    #[msg("Invalid referrer")]
    BadReferrer,
    #[msg("Terms are locked once the first buy is in")]
    TermsLocked,
    #[msg("Vesting cannot start yet")]
    TooEarly,
    #[msg("Vesting has not started")]
    NotVesting,
    #[msg("Nothing to claim yet")]
    NothingToClaim,
    #[msg("The first-claim window has closed")]
    AfterDeadline,
    #[msg("This allocation cannot be forfeited")]
    CannotForfeit,
    #[msg("Amount is zero or more than you have")]
    BadAmount,
}
