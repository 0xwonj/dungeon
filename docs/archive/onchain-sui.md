# Archived Sui On-Chain WIP

The Sui/Walrus/Move integration WIP was preserved before cleanup on:

- Branch: `archive/onchain-sui-wip-2026-05-11`
- Tag: `archive/onchain-sui-wip-2026-05-11`
- Snapshot commit message: `archive: preserve sui onchain integration wip`

It was removed from the active development line because the main runtime, CLI,
and ZK crates should stop at local, verifiable artifacts: checkpoints, action
logs, roots, journals, and proof files.

Future on-chain work should resume as a separate adapter, repository, or branch
that consumes those local artifacts without adding chain-specific dependencies
or workflows back into the core workspace.
