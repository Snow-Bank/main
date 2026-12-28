# Snowbank (Solana / Anchor)

**Work in progress. Unaudited, never deployed. Do not use with real funds.**

An Anchor program for a stepped-price SOL presale, vested SNOW claims, SOL referrals and a
stake-to-earn farm.

## Status
- `cargo test`: unit tests for the pure math only.
- No on-chain (instruction level) tests yet, and no frontend.
- Not implemented: inactive-stake sweeps, operation timelock, NFTs.
- The program ID in `lib.rs` is a placeholder. Run `anchor keys sync` with your own keypair.
- All economic parameters are set at initialization. None are decided.

## Build
```bash
cargo test
cargo build-sbf
```
