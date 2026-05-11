//! Top-level client orchestrating Runtime and Frontend layers.
//!
//! # Architecture
//!
//! ```text
//! Client (Top-level container)
//!   ├─→ Runtime (Game logic and state management)
//!   ├─→ Frontend (UI layer - CLI, GUI, etc.)
//! ```
//!
//! # Separation of Concerns
//!
//! - **Client**: Composition root, lifecycle management, layer coordination
//! - **Runtime**: Pure game logic, deterministic state transitions, event emission
//! - **Frontend**: User interaction, event consumption, rendering (via RuntimeHandle only)
//!
//! # Design Principles
//!
//! - **Dependency Injection**: Layers are injected into Client via builder
//! - **Trait-based Abstraction**: Frontend is a trait for extensibility
//! - **Single Responsibility**: Each layer has one clear purpose
//! - **Testability**: Mock implementations can be injected for testing

mod builder;

pub use builder::ClientBuilder;

// Re-export Frontend trait from client-frontend-core
pub use client_frontend_core::Frontend;

use anyhow::Result;
/// Top-level client container.
///
/// Orchestrates two independent layers:
/// - **Runtime**: Game state machine and event bus
/// - **Frontend**: UI rendering and user input (receives RuntimeHandle)
///
/// # Lifecycle
///
/// 1. Client::builder() constructs layers independently
/// 2. Client::run() starts runtime worker in background
/// 3. Client::run() transfers control to frontend (blocking)
/// 4. On frontend exit, runtime workers are cleaned up
pub struct Client {
    runtime: runtime::Runtime,
    frontend: Box<dyn Frontend>,
}

impl Client {
    /// Create a new ClientBuilder.
    pub fn builder() -> ClientBuilder {
        ClientBuilder::new()
    }

    /// Run the client.
    ///
    /// This method:
    /// 1. Starts the runtime worker in the background
    /// 2. Transfers control to the frontend (blocking until user quits)
    /// 3. Cleans up workers on exit
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - Runtime initialization fails
    /// - Frontend execution fails
    pub async fn run(self) -> Result<()> {
        let handle = self.runtime.handle();

        // Start runtime in background
        let mut runtime = self.runtime;
        let frontend_handle = handle.clone();
        let runtime_task = tokio::spawn(async move {
            if let Err(e) = runtime.run().await {
                tracing::error!("Runtime error: {}", e);
            }
        });

        // Run frontend (blocks until user quits)
        let mut frontend = self.frontend;
        let frontend_result = frontend.run(frontend_handle).await;

        // Cleanup workers
        runtime_task.abort();
        let _ = runtime_task.await;

        frontend_result
    }
}
