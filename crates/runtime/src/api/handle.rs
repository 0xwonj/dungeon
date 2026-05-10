//! Cloneable façade for issuing commands to the runtime.
//!
//! [`RuntimeHandle`] hides channel plumbing and offers async helpers for
//! stepping the simulation or streaming events from specific topics.
use std::sync::{Arc, RwLock};

use tokio::sync::{broadcast, mpsc, oneshot};

use game_core::{Action, EntityId, GameState};

use super::errors::{Result, RuntimeError};
use super::{ActionProvider, ProviderKind, ProviderRegistry};
use crate::events::{Event, EventBus, Topic};
use crate::repository::ActionBatch;
use crate::workers::persistence::Command as PersistenceCommand;
use crate::workers::simulation::Command as SimulationCommand;

/// Client-facing handle to interact with the runtime
///
/// # Concurrency Safety
///
/// Multiple clients can safely call methods concurrently. The underlying
/// [`SimulationWorker`] processes commands sequentially via a FIFO channel,
/// ensuring game state consistency without requiring explicit locks.
///
/// Provider methods use Arc<RwLock> for thread-safe access from both
/// Runtime::step() and external clients.
#[derive(Clone)]
pub struct RuntimeHandle {
    simulation_tx: mpsc::Sender<SimulationCommand>,
    persistence_tx: Option<mpsc::Sender<PersistenceCommand>>,
    event_bus: EventBus,
    providers: Arc<RwLock<ProviderRegistry>>,
    session_id: String,
}

impl RuntimeHandle {
    pub(crate) fn new(
        simulation_tx: mpsc::Sender<SimulationCommand>,
        persistence_tx: Option<mpsc::Sender<PersistenceCommand>>,
        event_bus: EventBus,
        providers: Arc<RwLock<ProviderRegistry>>,
        session_id: String,
    ) -> Self {
        Self {
            simulation_tx,
            persistence_tx,
            event_bus,
            providers,
            session_id,
        }
    }

    /// Prepare the next turn - determines which entity acts next and returns game state clone
    pub async fn prepare_next_turn(&self) -> Result<(EntityId, GameState)> {
        let (reply_tx, reply_rx) = oneshot::channel();

        self.simulation_tx
            .send(SimulationCommand::PrepareNextTurn { reply: reply_tx })
            .await
            .map_err(|_| RuntimeError::CommandChannelClosed)?;

        reply_rx.await.map_err(RuntimeError::ReplyChannelClosed)?
    }

    /// Execute an action for the current turn entity
    pub async fn execute_action(&self, action: Action) -> Result<()> {
        let (reply_tx, reply_rx) = oneshot::channel();

        self.simulation_tx
            .send(SimulationCommand::ExecuteAction {
                action,
                reply: reply_tx,
            })
            .await
            .map_err(|_| RuntimeError::CommandChannelClosed)?;

        reply_rx.await.map_err(RuntimeError::ReplyChannelClosed)?
    }

    /// Subscribe to events from a specific topic
    ///
    /// # Topics
    ///
    /// - `Topic::GameState` - Action execution and failures
    /// - `Topic::Proof` - ZK proof generation events
    pub fn subscribe(&self, topic: Topic) -> broadcast::Receiver<Event> {
        self.event_bus.subscribe(topic)
    }

    /// Subscribe to multiple topics at once
    ///
    /// Returns a map of topic to receiver for each requested topic.
    pub fn subscribe_multiple(
        &self,
        topics: &[Topic],
    ) -> std::collections::HashMap<Topic, broadcast::Receiver<Event>> {
        self.event_bus.subscribe_multiple(topics)
    }

    /// Query the current game state (read-only snapshot)
    pub async fn query_state(&self) -> Result<GameState> {
        let (reply_tx, reply_rx) = oneshot::channel();

        self.simulation_tx
            .send(SimulationCommand::QueryState { reply: reply_tx })
            .await
            .map_err(|_| RuntimeError::CommandChannelClosed)?;

        reply_rx.await.map_err(RuntimeError::ReplyChannelClosed)
    }

    // Persistence and checkpoint methods

    /// Create a manual checkpoint (save point).
    ///
    /// Returns the nonce (end_nonce) of the created checkpoint.
    /// The checkpoint includes the current game state and all actions since the last checkpoint.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - Persistence is not enabled
    /// - No active action batch exists
    /// - Failed to save state or batch metadata
    pub async fn create_checkpoint(&self) -> Result<u64> {
        let persistence_tx = self
            .persistence_tx
            .as_ref()
            .ok_or(RuntimeError::PersistenceNotEnabled)?;

        let (reply_tx, reply_rx) = oneshot::channel();

        persistence_tx
            .send(PersistenceCommand::CreateCheckpoint { reply: reply_tx })
            .await
            .map_err(|_| RuntimeError::CommandChannelClosed)?;

        reply_rx
            .await
            .map_err(RuntimeError::ReplyChannelClosed)?
            .map_err(|e| RuntimeError::PersistenceError(e.to_string()))
    }

    /// List all checkpoints (action batches).
    ///
    /// Returns all action batches for the current session, including InProgress.
    /// Caller should filter as needed (e.g., exclude InProgress for display).
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - Persistence is not enabled
    /// - Failed to read batch metadata from disk
    pub async fn list_all_checkpoints(&self) -> Result<Vec<ActionBatch>> {
        let persistence_tx = self
            .persistence_tx
            .as_ref()
            .ok_or(RuntimeError::PersistenceNotEnabled)?;

        let (reply_tx, reply_rx) = oneshot::channel();

        persistence_tx
            .send(PersistenceCommand::ListAllCheckpoints { reply: reply_tx })
            .await
            .map_err(|_| RuntimeError::CommandChannelClosed)?;

        reply_rx
            .await
            .map_err(RuntimeError::ReplyChannelClosed)?
            .map_err(|e| RuntimeError::PersistenceError(e.to_string()))
    }

    /// Get a specific checkpoint by its start nonce.
    ///
    /// Returns the action batch metadata if it exists.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - Persistence is not enabled
    /// - Failed to read batch metadata from disk
    pub async fn get_checkpoint(&self, start_nonce: u64) -> Result<Option<ActionBatch>> {
        let persistence_tx = self
            .persistence_tx
            .as_ref()
            .ok_or(RuntimeError::PersistenceNotEnabled)?;

        let (reply_tx, reply_rx) = oneshot::channel();

        persistence_tx
            .send(PersistenceCommand::GetCheckpoint {
                start_nonce,
                reply: reply_tx,
            })
            .await
            .map_err(|_| RuntimeError::CommandChannelClosed)?;

        reply_rx
            .await
            .map_err(RuntimeError::ReplyChannelClosed)?
            .map_err(|e| RuntimeError::PersistenceError(e.to_string()))
    }

    /// Load a saved game state from a specific nonce.
    ///
    /// Returns the game state if it exists (was checkpointed).
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - Persistence is not enabled
    /// - Failed to read state from disk
    pub async fn load_state(&self, nonce: u64) -> Result<Option<GameState>> {
        let persistence_tx = self
            .persistence_tx
            .as_ref()
            .ok_or(RuntimeError::PersistenceNotEnabled)?;

        let (reply_tx, reply_rx) = oneshot::channel();

        persistence_tx
            .send(PersistenceCommand::LoadState {
                nonce,
                reply: reply_tx,
            })
            .await
            .map_err(|_| RuntimeError::CommandChannelClosed)?;

        reply_rx
            .await
            .map_err(RuntimeError::ReplyChannelClosed)?
            .map_err(|e| RuntimeError::PersistenceError(e.to_string()))
    }

    /// Restore game state from a checkpoint (fully load and replace current state).
    ///
    /// This combines loading state from disk and restoring it in the simulation worker.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - Persistence is not enabled
    /// - State file does not exist for the given nonce
    /// - Failed to restore state in simulation worker
    pub async fn restore_state(&self, nonce: u64) -> Result<()> {
        // Load the state from disk
        let state = self.load_state(nonce).await?.ok_or_else(|| {
            RuntimeError::PersistenceError(format!("No state found at nonce {}", nonce))
        })?;

        // Then, restore it in the simulation worker
        let (reply_tx, reply_rx) = oneshot::channel();

        self.simulation_tx
            .send(SimulationCommand::RestoreState {
                state,
                reply: reply_tx,
            })
            .await
            .map_err(|_| RuntimeError::CommandChannelClosed)?;

        reply_rx.await.map_err(RuntimeError::ReplyChannelClosed)?
    }

    /// Update the status of an action batch (for manual workflow).
    ///
    /// This is used for local proof workflows where background workers update
    /// checkpoint and proof status.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - Persistence is not enabled
    /// - Batch not found at the given start_nonce
    /// - Failed to save updated batch
    pub async fn update_batch_status(
        &self,
        start_nonce: u64,
        status: crate::repository::ActionBatchStatus,
    ) -> Result<()> {
        let persistence_tx = self
            .persistence_tx
            .as_ref()
            .ok_or(RuntimeError::PersistenceNotEnabled)?;

        let (reply_tx, reply_rx) = oneshot::channel();

        persistence_tx
            .send(PersistenceCommand::UpdateBatchStatus {
                start_nonce,
                status,
                reply: reply_tx,
            })
            .await
            .map_err(|_| RuntimeError::CommandChannelClosed)?;

        reply_rx
            .await
            .map_err(RuntimeError::ReplyChannelClosed)?
            .map_err(|e| RuntimeError::PersistenceError(e.to_string()))
    }

    /// Read action log for a specific batch.
    ///
    /// Returns the raw action log bytes for the batch starting at start_nonce.
    /// This is used by local inspection and proof artifact workflows.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - Persistence is not enabled
    /// - Action log file not found
    /// - Failed to read action log
    pub async fn get_action_log(&self, start_nonce: u64) -> Result<Vec<u8>> {
        let persistence_tx = self
            .persistence_tx
            .as_ref()
            .ok_or(RuntimeError::PersistenceNotEnabled)?;

        let (reply_tx, reply_rx) = oneshot::channel();

        persistence_tx
            .send(PersistenceCommand::GetActionLog {
                start_nonce,
                reply: reply_tx,
            })
            .await
            .map_err(|_| RuntimeError::CommandChannelClosed)?;

        reply_rx
            .await
            .map_err(RuntimeError::ReplyChannelClosed)?
            .map_err(|e| RuntimeError::PersistenceError(e.to_string()))
    }

    /// Get the session ID for this runtime instance.
    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    /// Get a reference to the event bus for advanced usage
    pub fn event_bus(&self) -> &EventBus {
        &self.event_bus
    }

    // Provider management methods (synchronous - use Arc<RwLock>)

    /// Register a provider for a specific kind.
    ///
    /// The provider will be stored and can be used by entities bound to this kind.
    /// If a provider already exists for this kind, it will be replaced.
    pub fn register_provider(
        &self,
        kind: ProviderKind,
        provider: impl ActionProvider + 'static,
    ) -> Result<()> {
        let mut registry = self
            .providers
            .write()
            .map_err(|_| RuntimeError::LockPoisoned)?;
        registry.register(kind, provider);
        Ok(())
    }

    /// Bind an entity to a specific provider kind.
    ///
    /// The entity will use the provider registered for this kind.
    /// This can be called at runtime to switch an entity's AI or control method.
    pub fn bind_entity_provider(&self, entity: EntityId, kind: ProviderKind) -> Result<()> {
        let mut registry = self
            .providers
            .write()
            .map_err(|_| RuntimeError::LockPoisoned)?;
        registry.bind_entity(entity, kind);
        Ok(())
    }

    /// Unbind an entity, reverting it to the default provider.
    ///
    /// Returns the previous provider kind if the entity was explicitly bound.
    pub fn unbind_entity_provider(&self, entity: EntityId) -> Result<Option<ProviderKind>> {
        let mut registry = self
            .providers
            .write()
            .map_err(|_| RuntimeError::LockPoisoned)?;
        Ok(registry.unbind_entity(entity))
    }

    /// Set the default provider kind for unmapped entities.
    ///
    /// This is used as a fallback when an entity has no explicit binding.
    pub fn set_default_provider(&self, kind: ProviderKind) -> Result<()> {
        let mut registry = self
            .providers
            .write()
            .map_err(|_| RuntimeError::LockPoisoned)?;
        registry.set_default(kind);
        Ok(())
    }

    /// Get the provider kind for an entity.
    ///
    /// Returns the explicitly bound kind, or the default if not bound.
    pub fn get_entity_provider_kind(&self, entity: EntityId) -> Result<ProviderKind> {
        let registry = self
            .providers
            .read()
            .map_err(|_| RuntimeError::LockPoisoned)?;
        Ok(registry.get_entity_kind(entity))
    }

    /// Check if a provider is registered for a specific kind.
    pub fn is_provider_registered(&self, kind: ProviderKind) -> Result<bool> {
        let registry = self
            .providers
            .read()
            .map_err(|_| RuntimeError::LockPoisoned)?;
        Ok(registry.has(kind))
    }
}
