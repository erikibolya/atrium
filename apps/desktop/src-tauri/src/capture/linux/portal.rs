//! One short-lived ScreenCast session per explicit capture. No restore token,
//! global PipeWire connection, or access to the user's screenshot directory.

use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::time::Duration;

use ashpd::desktop::screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType};
use ashpd::desktop::{PersistMode, ResponseError, Session};
use futures_util::StreamExt;
use tauri::async_runtime;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::timeout;

use super::{failed, invalid_source, unavailable, CaptureCommandError, CaptureResult, Source};

const RPC_TIMEOUT: Duration = Duration::from_secs(3);
const PICK_TIMEOUT: Duration = Duration::from_secs(90);

fn portal_error(err: ashpd::Error) -> CaptureCommandError {
    match err {
        ashpd::Error::Response(ResponseError::Cancelled) => {
            CaptureCommandError::new("capture_cancelled", "Screen sharing was cancelled.")
        }
        _ => failed(),
    }
}

async fn connect() -> ashpd::Result<Screencast> {
    // Dropping the private connection also releases a pending request if
    // the portal goes away or never answers CreateSession.
    let connection = ashpd::zbus::Connection::session().await?;
    // Let the system identify the requesting desktop entry in its prompt.
    // Older portals and already identified clients can reject registration.
    let _ = ashpd::register_host_app_with_connection(
        connection.clone(),
        crate::auth::KEYRING_SERVICE.parse()?,
    )
    .await;
    Screencast::with_connection(connection).await
}

/// Read-only capability detection. Never call Start when enumerating sources.
pub(super) fn available() -> SourceType {
    async_runtime::block_on(async {
        timeout(RPC_TIMEOUT, async {
            connect().await?.available_source_types().await
        })
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default()
    })
}

pub(super) struct Grant {
    pub fd: OwnedFd,
    pub node: u32,
    pub serial: Option<u64>,
    session: Arc<Session<Screencast>>,
    watcher: JoinHandle<()>,
}

impl Grant {
    pub fn request(source: Source, video: bool) -> CaptureResult<Self> {
        async_runtime::block_on(async {
            let (portal, session) = timeout(RPC_TIMEOUT, async {
                let portal = connect().await?;
                let session = portal.create_session(Default::default()).await?;
                Ok::<_, ashpd::Error>((portal, session))
            })
            .await
            .map_err(|_| unavailable())?
            .map_err(portal_error)?;
            let session = Arc::new(session);
            let watched = Arc::clone(&session);
            let (ready, subscribed) = oneshot::channel();
            let watcher = tokio::spawn(async move {
                if let Ok(events) = watched.receive_closed().await {
                    futures_util::pin_mut!(events);
                    let _ = ready.send(());
                    let _ = events.next().await;
                }
            });
            let result = timeout(PICK_TIMEOUT, async {
                subscribed.await.map_err(|_| failed())?;
                let mut options = SelectSourcesOptions::default()
                    .set_sources(source.kind())
                    .set_multiple(false)
                    .set_persist_mode(PersistMode::DoNot);
                if video
                    && portal
                        .available_cursor_modes()
                        .await
                        .unwrap_or_default()
                        .contains(CursorMode::EMBEDDED)
                {
                    options = options.set_cursor_mode(CursorMode::EMBEDDED);
                }
                portal
                    .select_sources(&session, options)
                    .await
                    .map_err(portal_error)?
                    .response()
                    .map_err(portal_error)?;
                let selection = portal
                    .start(&session, None, Default::default())
                    .await
                    .map_err(portal_error)?
                    .response()
                    .map_err(portal_error)?;
                let [stream] = selection.streams() else {
                    return Err(invalid_source());
                };
                let node = stream.pipe_wire_node_id();
                if node == 0
                    || node == u32::MAX
                    || stream
                        .source_type()
                        .is_some_and(|kind| kind != source.kind())
                {
                    return Err(invalid_source());
                }
                let fd = portal
                    .open_pipe_wire_remote(&session, Default::default())
                    .await
                    .map_err(portal_error)?;
                Ok((fd, node, stream.pipewire_serial()))
            })
            .await
            .unwrap_or_else(|_| {
                Err(CaptureCommandError::new(
                    "capture_timeout",
                    "The screen sharing request timed out.",
                ))
            });
            let (fd, node, serial) = match result {
                Ok(values) => values,
                Err(error) => {
                    watcher.abort();
                    let _ = timeout(RPC_TIMEOUT, session.close()).await;
                    return Err(error);
                }
            };
            Ok(Self {
                session,
                fd,
                node,
                serial,
                watcher,
            })
        })
    }

    pub fn closed(&self) -> bool {
        self.watcher.is_finished()
    }
}

impl Drop for Grant {
    fn drop(&mut self) {
        self.watcher.abort();
        async_runtime::block_on(async {
            let _ = timeout(RPC_TIMEOUT, self.session.close()).await;
        });
    }
}
