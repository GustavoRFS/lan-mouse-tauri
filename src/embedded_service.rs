use crate::{config::Config, service::Service};
use lan_mouse_ipc::IpcListenerCreationError;
use std::{
    sync::mpsc::{self, SyncSender},
    thread::{self, JoinHandle},
};
use thiserror::Error;
use tokio::{sync::oneshot, task::LocalSet};

/// Errors while starting or stopping a service hosted by the desktop app.
#[derive(Debug, Error)]
pub enum EmbeddedServiceError {
    #[error("could not start embedded service thread: {0}")]
    ThreadSpawn(#[from] std::io::Error),
    #[error("embedded service failed to start: {0}")]
    Startup(String),
    #[error("another service instance already owns the listener")]
    AlreadyRunning,
    #[error("embedded service thread stopped before reporting startup")]
    StartupChannelClosed,
    #[error("embedded service thread panicked")]
    ThreadPanicked,
    #[error("embedded service failed: {0}")]
    Service(String),
}

/// Owns the thread and shutdown signal for an in-process `Service`.
///
/// The service uses `spawn_local` in several backends, so it runs on a
/// dedicated current-thread Tokio runtime with its own `LocalSet`.
pub struct EmbeddedService {
    shutdown: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<Result<(), String>>>,
}

enum StartupMessage {
    Ready,
    AlreadyRunning,
    Failed(String),
}

impl EmbeddedService {
    /// Start the service and return after its IPC listener has been created.
    pub fn start(config: Config) -> Result<Self, EmbeddedServiceError> {
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let (shutdown_tx, shutdown_rx) = oneshot::channel();
        let worker = thread::Builder::new()
            .name("lan-mouse-service".into())
            .spawn(move || run_service_thread(config, ready_tx, shutdown_rx))?;

        match ready_rx.recv() {
            Ok(StartupMessage::Ready) => Ok(Self {
                shutdown: Some(shutdown_tx),
                thread: Some(worker),
            }),
            Ok(StartupMessage::AlreadyRunning) => {
                let _ = worker.join();
                Err(EmbeddedServiceError::AlreadyRunning)
            }
            Ok(StartupMessage::Failed(error)) => {
                let _ = worker.join();
                Err(EmbeddedServiceError::Startup(error))
            }
            Err(_) => match worker.join() {
                Ok(Err(error)) => Err(EmbeddedServiceError::Startup(error)),
                Ok(Ok(())) => Err(EmbeddedServiceError::StartupChannelClosed),
                Err(_) => Err(EmbeddedServiceError::ThreadPanicked),
            },
        }
    }

    /// Signal graceful shutdown and wait for service workers to terminate.
    pub fn shutdown(mut self) -> Result<(), EmbeddedServiceError> {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        let Some(worker) = self.thread.take() else {
            return Ok(());
        };
        match worker.join() {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => Err(EmbeddedServiceError::Service(error)),
            Err(_) => Err(EmbeddedServiceError::ThreadPanicked),
        }
    }
}

impl Drop for EmbeddedService {
    fn drop(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
    }
}

fn run_service_thread(
    config: Config,
    ready: SyncSender<StartupMessage>,
    shutdown: oneshot::Receiver<()>,
) -> Result<(), String> {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            let message = error.to_string();
            let _ = ready.send(StartupMessage::Failed(message.clone()));
            return Err(message);
        }
    };

    runtime.block_on(LocalSet::new().run_until(async move {
        let mut service = match Service::new(config).await {
            Ok(service) => service,
            Err(error) => {
                let already_running = matches!(
                    error,
                    crate::service::ServiceError::IpcListen(
                        IpcListenerCreationError::AlreadyRunning
                    )
                );
                let message = error.to_string();
                let _ = ready.send(if already_running {
                    StartupMessage::AlreadyRunning
                } else {
                    StartupMessage::Failed(message.clone())
                });
                return Err(message);
            }
        };

        let _ = ready.send(StartupMessage::Ready);
        service
            .run_until(async move {
                let _ = shutdown.await;
            })
            .await
            .map_err(|error| error.to_string())
    }))
}
