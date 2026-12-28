//! Pure arithmetic, unit tested with `cargo test`.

pub const LAMPORTS_PER_SOL: u128 = 1_000_000_000;
pub const BPS: u128 = 10_000;
pub const ACC_PRECISION: u128 = 1_000_000_000_000;
/// Upper bound on presale price steps, so `tokens_for` has bounded compute.
pub const MAX_STEPS: u64 = 100;

/// Tokens (base units) per SOL on step `k`. Price rises linearly by `step_bps` of the base
/// price per step.
pub fn rate_at(base: u64, step_bps: u16, k: u64) -> u64 {
    (base as u128 * BPS / (BPS + k as u128 * step_bps as u128)) as u64
}

/// Tokens bought by `amount` lamports when `raised` lamports are already in.
/// A buy that crosses steps pays each step's price for the part inside it.
pub fn tokens_for(base: u64, step_lamports: u64, step_bps: u16, raised: u64, amount: u64) -> Option<u64> {
    if step_lamports == 0 {
        return None;
    }
    let end = raised.checked_add(amount)?;
    let mut at = raised;
    let mut out: u128 = 0;
    for _ in 0..=MAX_STEPS {
        if at >= end {
            return u64::try_from(out).ok();
        }
        let k = at / step_lamports;
        let step_end = k.checked_add(1)?.checked_mul(step_lamports)?.min(end);
        out = out.checked_add((step_end - at) as u128 * rate_at(base, step_bps, k) as u128 / LAMPORTS_PER_SOL)?;
        at = step_end;
    }
    None
}

pub fn bps_of(amount: u64, bps: u16) -> u64 {
    (amount as u128 * bps as u128 / BPS) as u64
}

/// Amount of a grant unlocked at `now`: `upon` at start, then `interval_bps` each interval.
pub fn unlocked(total: u64, upon_bps: u16, interval_bps: u16, interval_secs: i64, start: i64, now: i64) -> u64 {
    if start == 0 || now < start || interval_secs <= 0 {
        return 0;
    }
    let n = ((now - start) / interval_secs) as u128;
    let bps = (upon_bps as u128 + n.saturating_mul(interval_bps as u128)).min(BPS);
    (total as u128 * bps / BPS) as u64
}

/// `floor(amount * acc / ACC_PRECISION)` without the intermediate overflow.
/// `acc / ACC_PRECISION` never exceeds the farm cap (a u64), so both terms fit in u128.
pub fn share_value(amount: u64, acc: u128) -> u128 {
    let a = amount as u128;
    a * (acc / ACC_PRECISION) + a * (acc % ACC_PRECISION) / ACC_PRECISION
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOL: u64 = 1_000_000_000;

    #[test]
    fn price_steps_up() {
        assert_eq!(rate_at(1_000, 500, 0), 1_000);
        assert!(rate_at(1_000, 500, 1) < 1_000);
        assert_eq!(rate_at(1_000, 10_000, 1), 500);
    }

    #[test]
    fn buy_across_steps_pays_each_price() {
        // 10 SOL steps, price doubles on step 1: 1 SOL at each side of the boundary.
        let t = tokens_for(1_000_000, 10 * SOL, 10_000, 9 * SOL, 2 * SOL).unwrap();
        assert_eq!(t, 1_000_000 + 500_000);
    }

    #[test]
    fn splitting_a_buy_never_pays_more_tokens() {
        let whole = tokens_for(777_777, 3 * SOL, 700, 0, 10 * SOL).unwrap();
        let a = tokens_for(777_777, 3 * SOL, 700, 0, 4 * SOL + 7).unwrap();
        let b = tokens_for(777_777, 3 * SOL, 700, 4 * SOL + 7, 6 * SOL - 7).unwrap();
        assert!(a + b <= whole);
    }

    #[test]
    fn too_many_steps_is_rejected() {
        assert_eq!(tokens_for(1, 1, 0, 0, MAX_STEPS + 2), None);
    }

    #[test]
    fn vesting_schedule() {
        let u = |now| unlocked(1_000, 2_000, 1_000, 100, 1_000, now);
        assert_eq!(u(999), 0);
        assert_eq!(u(1_000), 200);
        assert_eq!(u(1_099), 200);
        assert_eq!(u(1_100), 300);
        assert_eq!(u(1_800), 1_000);
        assert_eq!(u(i64::MAX), 1_000);
    }

    #[test]
    fn share_value_matches_floor_and_does_not_overflow() {
        assert_eq!(share_value(7, 3 * ACC_PRECISION / 2), 10);
        share_value(u64::MAX, u64::MAX as u128 * ACC_PRECISION);
    }
}
