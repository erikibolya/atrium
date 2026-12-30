//! One short-lived ScreenCast session per explicit capture. No restore token,
//! global PipeWire connection, or access to the user's screenshot directory.

use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ashpd::desktop::screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType};
use ashpd::desktop::{PersistMode, ResponseError, Session};
use futures_util::StreamExt;
use tauri::async_runtime;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::timeout;

use super::{
    failed, invalid_source, unavailable, video::Startup, CaptureCommandError, CaptureResult, Source,
};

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
    pub granted_at: Instant,
    pub fd: OwnedFd,
    pub node: u32,
    pub serial: Option<u64>,
    session: Arc<Session<Screencast>>,
    watcher: JoinHandle<()>,
}

impl Grant {
    pub fn request(source: Source, video: Option<&Startup>) -> CaptureResult<Self> {
        async_runtime::block_on(async {
            if let Some(video) = video {
                video.check()?;
            }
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
            let mut watcher = tokio::spawn(async move {
                if let Ok(events) = watched.receive_closed().await {
                    futures_util::pin_mut!(events);
                    let _ = ready.send(());
                    let _ = events.next().await;
                }
            });
            let pick = async {
                subscribed.await.map_err(|_| failed())?;
                let mut options = SelectSourcesOptions::default()
                    .set_sources(source.kind())
                    .set_multiple(false)
                    .set_persist_mode(PersistMode::DoNot);
                if video.is_some()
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
                let granted_at = Instant::now();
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
                let remote = portal.open_pipe_wire_remote(&session, Default::default());
                let fd = match video {
                    Some(video) => timeout(video.remaining(granted_at)?, remote)
                        .await
                        .map_err(|_| failed())?,
                    None => remote.await,
                }
                .map_err(portal_error)?;
                Ok((fd, node, stream.pipewire_serial(), granted_at))
            };
            let guarded = while_owned(video, pick_until_closed(&mut watcher, pick));
            let result = timeout(PICK_TIMEOUT, guarded).await.unwrap_or_else(|_| {
                Err(CaptureCommandError::new(
                    "capture_timeout",
                    "The screen sharing request timed out.",
                ))
            });
            let (fd, node, serial, granted_at) = match result {
                Ok(values) => values,
                Err(error) => {
                    watcher.abort();
                    let _ = timeout(RPC_TIMEOUT, session.close()).await;
                    return Err(error);
                }
            };
            Ok(Self {
                granted_at,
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

async fn pick_until_closed<T>(
    watcher: &mut JoinHandle<()>,
    request: impl std::future::Future<Output = CaptureResult<T>>,
) -> CaptureResult<T> {
    // Preserve an explicit picker cancellation when both sides wake together.
    // A successful reply still needs a live watcher. Borrow it so the same
    // subscription continues monitoring the grant after the picker returns.
    let value = tokio::select! {
        biased;
        result = request => result?,
        _ = &mut *watcher => return Err(failed()),
    };
    if watcher.is_finished() {
        return Err(failed());
    }
    Ok(value)
}

// Keep polling the same portal request; dropping it on cancellation goes
// through the same watcher/session cleanup as a rejected selection.
pub(super) async fn while_owned<T>(
    video: Option<&Startup>,
    request: impl std::future::Future<Output = CaptureResult<T>>,
) -> CaptureResult<T> {
    let Some(video) = video else {
        return request.await;
    };
    let mut request = std::pin::pin!(request);
    loop {
        video.check()?;
        if let Ok(result) = timeout(Duration::from_millis(50), &mut request).await {
            video.check()?;
            return result;
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::task::Poll;

    #[tokio::test]
    async fn successful_pick_keeps_the_same_watcher_live() {
        let (close, events) = oneshot::channel::<()>();
        let mut watcher = tokio::spawn(async move {
            events.await.unwrap();
        });
        assert_eq!(
            pick_until_closed(&mut watcher, async { Ok(42) })
                .await
                .unwrap(),
            42
        );
        assert!(!watcher.is_finished());
        close.send(()).unwrap();
        watcher.await.unwrap();
    }

    #[tokio::test]
    async fn pending_pick_ends_on_closed_or_watcher_loss() {
        for lost in [false, true] {
            check_race(lost, None, "capture_failed").await;
        }
    }

    #[tokio::test]
    async fn closed_rejects_simultaneous_media_but_preserves_picker_cancellation() {
        for lost in [false, true] {
            check_race(lost, Some(Ok(42)), "capture_failed").await;
            let cancelled = portal_error(ashpd::Error::Response(ResponseError::Cancelled));
            check_race(lost, Some(Err(cancelled)), "capture_cancelled").await;
        }
    }

    async fn check_race(lost: bool, result: Option<CaptureResult<u32>>, expected: &str) {
        let (close, events) = oneshot::channel::<()>();
        let (done, ended) = oneshot::channel::<()>();
        let mut watcher = tokio::spawn(async move {
            let _done = done;
            events.await.unwrap();
        });
        let abort = watcher.abort_handle();
        let (reply, response) = oneshot::channel();
        let pick = pick_until_closed(&mut watcher, async { response.await.unwrap() });
        tokio::pin!(pick);
        assert!(futures_util::poll!(&mut pick).is_pending());
        if lost {
            abort.abort();
        } else {
            close.send(()).unwrap();
        }
        // On the single-thread runtime the task has exited before we
        // resume. Make the optional reply ready in the same picker poll.
        ended.await.unwrap_err();
        assert!(abort.is_finished());
        if let Some(result) = result {
            reply.send(result).unwrap();
        }
        let Poll::Ready(Err(error)) = futures_util::poll!(&mut pick) else {
            panic!("selection must fail after watcher ended (lost={lost})");
        };
        assert_eq!(error.code, expected);
    }
}
