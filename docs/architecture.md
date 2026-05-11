# Architecture

Dungeon is organized as a deterministic Rust workspace with local persistence,
replayable protocol records, and proving around `game-core`.

```text
client
  -> client-bootstrap
  -> client-frontend-core / client-frontend-cli
  -> runtime
       -> workers: simulation, persistence, prover
       -> repository: action logs, batches, states, events
       -> oracle: content-backed read models
  -> game-protocol
  -> game-core
  -> game-content
  -> zk
```

## Direction

The long-term architecture centers on a replayable session protocol instead of
runtime internals. `game-core` remains the deterministic rules engine, while
`game-protocol` defines the stable records that tools, persistence, proving,
and future adapters consume:

- `SessionHeader`: immutable session commitments
- `ActionEnvelope`: ordered action input for replay and execution
- `TransitionReceipt`: state-root transition record with delta and facts
- `SessionTranscript`: append-only replay input
- `ReceiptBatch`: proof and inspection batch boundary

This lets replay, balance simulation, save/load, and proof generation share the
same contracts instead of growing separate data formats.

## Runtime Flow

1. `client-bootstrap` builds content-backed oracles and configures `runtime`.
2. `runtime` owns the simulation worker and event bus.
3. User and AI actions are applied through deterministic `game-core` state
   transitions.
4. The persistence worker writes checkpoints and action batches.
5. Protocol receipts become the common boundary for replay/proving/tooling.
6. The prover worker consumes completed batches and writes local proof files.
7. The CLI reads checkpoints and proof status through `RuntimeHandle`.

## Local Proof Boundary

The active runtime stops at local artifacts:

- oracle root
- seed commitment
- initial, previous, and next state roots
- action root
- journal or public values
- proof bytes and proof metadata
- transition receipts

External verifiers or deployment adapters should consume these artifacts from a
separate integration layer instead of adding protocol-specific dependencies to
the core workspace.
