# Architecture

Dungeon is organized as a deterministic Rust workspace with local persistence
and proving around `game-core`.

```text
client
  -> client-bootstrap
  -> client-frontend-core / client-frontend-cli
  -> runtime
       -> workers: simulation, persistence, prover
       -> repository: action logs, batches, states, events
       -> oracle: content-backed read models
  -> game-core
  -> game-content
  -> zk
```

## Runtime Flow

1. `client-bootstrap` builds content-backed oracles and configures `runtime`.
2. `runtime` owns the simulation worker and event bus.
3. User and AI actions are applied through deterministic `game-core` state
   transitions.
4. The persistence worker writes checkpoints and action batches.
5. The prover worker consumes completed batches and writes local proof files.
6. The CLI reads checkpoints and proof status through `RuntimeHandle`.

## Local Proof Boundary

The active runtime stops at local artifacts:

- oracle root
- seed commitment
- initial, previous, and next state roots
- action root
- journal or public values
- proof bytes and proof metadata

External verifiers or deployment adapters should consume these artifacts from a
separate integration layer instead of adding protocol-specific dependencies to
the core workspace.
