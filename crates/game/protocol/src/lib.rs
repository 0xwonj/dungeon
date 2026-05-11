//! Replayable and provable session protocol contracts.
//!
//! This crate is intentionally small: it defines the stable records shared by
//! runtime execution, persistence, replay tooling, and proof generation. Game
//! rules stay in `game-core`; workers, files, and UI stay outside this crate.

use game_core::{Action, EntityId, GameState, StateDelta, Tick};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Canonical 32-byte commitment used for state, content, action, and receipt roots.
pub type Commitment = [u8; 32];

/// Protocol-level result.
pub type Result<T> = std::result::Result<T, ProtocolError>;

/// Errors produced while building protocol records.
#[derive(Debug, thiserror::Error)]
pub enum ProtocolError {
    #[error("failed to serialize protocol value: {0}")]
    Serialization(String),
}

/// Versioned commitment to all content visible to a session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentCommitment {
    /// Human-readable content version or build identifier.
    pub version: String,
    /// Root over the complete oracle snapshot consumed by game execution.
    pub oracle_root: Commitment,
    /// Optional root over maps for tooling and future partial witnesses.
    pub map_root: Option<Commitment>,
    /// Optional root over actor templates.
    pub actor_root: Option<Commitment>,
    /// Optional root over item definitions.
    pub item_root: Option<Commitment>,
    /// Optional root over action profiles.
    pub action_profile_root: Option<Commitment>,
    /// Optional root over game configuration tables.
    pub config_root: Option<Commitment>,
}

impl ContentCommitment {
    /// Create a minimal content commitment from the aggregate oracle root.
    pub fn new(version: impl Into<String>, oracle_root: Commitment) -> Self {
        Self {
            version: version.into(),
            oracle_root,
            map_root: None,
            actor_root: None,
            item_root: None,
            action_profile_root: None,
            config_root: None,
        }
    }
}

/// Commitment to a state snapshot at a specific point in a session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateCommitment {
    pub nonce: u64,
    pub clock: Tick,
    pub state_root: Commitment,
}

impl StateCommitment {
    /// Build a state commitment from the canonical game state serializer.
    pub fn from_state(nonce: u64, state: &GameState) -> Self {
        Self {
            nonce,
            clock: state.turn.clock,
            state_root: state.compute_state_root(),
        }
    }
}

/// Immutable session parameters needed to replay and verify a transcript.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionHeader {
    pub session_id: String,
    pub content: ContentCommitment,
    pub seed_commitment: Commitment,
    pub initial_state: StateCommitment,
}

/// Ordered action record submitted to a session executor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionEnvelope {
    pub session_id: String,
    pub nonce: u64,
    pub actor: EntityId,
    pub action: Action,
    pub oracle_root: Commitment,
    pub seed_commitment: Commitment,
}

impl ActionEnvelope {
    /// Create an envelope and derive `actor` from the enclosed action.
    pub fn new(
        session_id: impl Into<String>,
        nonce: u64,
        action: Action,
        oracle_root: Commitment,
        seed_commitment: Commitment,
    ) -> Self {
        let actor = action.actor();
        Self {
            session_id: session_id.into(),
            nonce,
            actor,
            action,
            oracle_root,
            seed_commitment,
        }
    }

    /// Hash this envelope using the protocol serializer.
    pub fn hash(&self) -> Result<Commitment> {
        hash_serializable(self)
    }
}

/// Facts captured around a deterministic transition.
///
/// These fields start as explicit placeholders so replay and persistence can
/// standardize on the receipt shape before each action/effect reports detailed
/// proof facts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransitionFacts {
    pub pre_validation: ValidationFacts,
    pub execution: ExecutionFacts,
    pub post_validation: ValidationFacts,
}

/// Validation facts emitted before or after execution.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationFacts {
    pub checks: Vec<Fact>,
}

/// Execution facts emitted while applying effects.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionFacts {
    pub effects: Vec<Fact>,
}

/// A named deterministic fact for replay, inspection, and future witness generation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fact {
    pub code: String,
    pub value: FactValue,
}

/// Compact protocol value for facts that should remain stable across tools.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FactValue {
    Bool(bool),
    U64(u64),
    I64(i64),
    Bytes(Vec<u8>),
    Text(String),
    Commitment(Commitment),
}

/// Receipt proving one ordered action transition from one state root to the next.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransitionReceipt {
    pub session_id: String,
    pub nonce: u64,
    pub actor: EntityId,
    pub action_hash: Commitment,
    pub before_state: StateCommitment,
    pub after_state: StateCommitment,
    pub oracle_root: Commitment,
    pub seed_commitment: Commitment,
    pub delta: StateDelta,
    pub facts: TransitionFacts,
}

impl TransitionReceipt {
    /// Build a receipt from an executed action envelope and the resulting state delta.
    pub fn from_transition(
        envelope: &ActionEnvelope,
        before_state: &GameState,
        after_state: &GameState,
        delta: StateDelta,
        facts: TransitionFacts,
    ) -> Result<Self> {
        Ok(Self {
            session_id: envelope.session_id.clone(),
            nonce: envelope.nonce,
            actor: envelope.actor,
            action_hash: envelope.hash()?,
            before_state: StateCommitment::from_state(envelope.nonce, before_state),
            after_state: StateCommitment::from_state(envelope.nonce + 1, after_state),
            oracle_root: envelope.oracle_root,
            seed_commitment: envelope.seed_commitment,
            delta,
            facts,
        })
    }

    /// Hash this receipt using the protocol serializer.
    pub fn hash(&self) -> Result<Commitment> {
        hash_serializable(self)
    }
}

/// Append-only action transcript for deterministic replay.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTranscript {
    pub header: SessionHeader,
    pub actions: Vec<ActionEnvelope>,
}

/// Ordered batch of transition receipts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptBatch {
    pub session_id: String,
    pub start_nonce: u64,
    pub end_nonce: u64,
    pub receipts: Vec<TransitionReceipt>,
}

impl ReceiptBatch {
    /// Hash this batch using the protocol serializer.
    pub fn hash(&self) -> Result<Commitment> {
        hash_serializable(self)
    }
}

/// Hash any serializable protocol value with bincode + SHA-256.
pub fn hash_serializable<T>(value: &T) -> Result<Commitment>
where
    T: Serialize,
{
    let bytes =
        bincode::serialize(value).map_err(|e| ProtocolError::Serialization(e.to_string()))?;
    Ok(Sha256::digest(bytes).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_core::{ActionInput, ActionKind, CharacterAction};

    const ROOT_A: Commitment = [1; 32];
    const ROOT_B: Commitment = [2; 32];

    fn wait_action() -> Action {
        Action::Character(CharacterAction::new(
            EntityId::PLAYER,
            ActionKind::Wait,
            ActionInput::None,
        ))
    }

    #[test]
    fn action_envelope_derives_actor() {
        let envelope = ActionEnvelope::new("session", 7, wait_action(), ROOT_A, ROOT_B);
        assert_eq!(envelope.actor, EntityId::PLAYER);
    }

    #[test]
    fn hashes_are_deterministic() {
        let envelope = ActionEnvelope::new("session", 7, wait_action(), ROOT_A, ROOT_B);
        assert_eq!(envelope.hash().unwrap(), envelope.hash().unwrap());
    }

    #[test]
    fn receipt_links_state_roots() {
        let before = GameState::with_player();
        let after = before.clone();
        let action = wait_action();
        let delta = StateDelta::from_states(action.clone(), &before, &after);
        let envelope = ActionEnvelope::new("session", 0, action, ROOT_A, ROOT_B);

        let receipt = TransitionReceipt::from_transition(
            &envelope,
            &before,
            &after,
            delta,
            TransitionFacts::default(),
        )
        .unwrap();

        assert_eq!(receipt.before_state.state_root, before.compute_state_root());
        assert_eq!(receipt.after_state.state_root, after.compute_state_root());
        assert_eq!(receipt.hash().unwrap(), receipt.hash().unwrap());
    }
}
