//! Multipart backpressure for the visual routes. Multer drains every ready
//! frame into a `BytesMut` before returning a field chunk. Pace the input even
//! when it is a single large frame or a producer that never blocks.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, ready};

use axum::body::{Body, BodyDataStream, Bytes};
use axum::extract::Request;
use axum::extract::multipart::Field;
use tokio_stream::Stream;

use super::{ApiError, ApiResult, multipart_error, payload_too_large_error};
use crate::artifacts::service::store_error;
use crate::artifacts::{ArtifactStore, ArtifactStoreError, StagedUpload};

const FRAME: usize = 64 * 1024;
const BLOCK: usize = 128 * 1024;
// Includes preamble, part headers, boundaries and as-yet unconsumed data.
// In particular, waiting for a missing delimiter cannot grow the buffer
// to the video cap. Only bytes delivered to the per-field caps earn credit.
const MAX_OUTSTANDING: usize = 1024 * 1024;

pub(super) struct Framing(Arc<AtomicUsize>);

struct Paced {
    body: BodyDataStream,
    pending: Bytes,
    outstanding: Arc<AtomicUsize>,
    pause: bool,
}

impl Stream for Paced {
    type Item = Result<Bytes, axum::Error>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if self.pause {
            self.pause = false;
            cx.waker().wake_by_ref();
            return Poll::Pending;
        }
        if self.pending.is_empty() {
            self.pending = match ready!(Pin::new(&mut self.body).poll_next(cx)) {
                Some(Ok(frame)) => frame,
                other => return Poll::Ready(other),
            };
        }
        let len = self.pending.len().min(FRAME);
        if self.outstanding.fetch_add(len, Ordering::Relaxed) + len > MAX_OUTSTANDING {
            return Poll::Ready(Some(Err(axum::Error::new(io::Error::from(
                io::ErrorKind::InvalidData,
            )))));
        }
        self.pause = true;
        Poll::Ready(Some(Ok(self.pending.split_to(len))))
    }
}

impl Framing {
    pub(super) fn pace(request: Request) -> (Request, Self) {
        let outstanding = Arc::new(AtomicUsize::new(0));
        let request = request.map(|body| {
            Body::from_stream(Paced {
                body: body.into_data_stream(),
                pending: Bytes::new(),
                outstanding: Arc::clone(&outstanding),
                pause: false,
            })
        });
        (request, Self(outstanding))
    }

    pub(super) async fn chunk(&self, field: &mut Field<'_>) -> ApiResult<Option<Bytes>> {
        let chunk = field.chunk().await.map_err(|_| multipart_error())?;
        if let Some(data) = &chunk {
            self.0.fetch_sub(data.len(), Ordering::Relaxed);
        }
        Ok(chunk)
    }

    pub(super) async fn media(
        &self,
        mut field: Field<'_>,
        store: &ArtifactStore,
        limit: u64,
    ) -> ApiResult<StagedUpload> {
        let store = store.clone();
        let mut staged = blocking(move || store.stage_upload()).await?;
        let mut buffer = Vec::with_capacity(BLOCK);
        let mut remaining = limit;
        while let Some(mut chunk) = self.chunk(&mut field).await? {
            remaining = remaining
                .checked_sub(chunk.len() as u64)
                .ok_or_else(|| payload_too_large_error(limit))?;
            while !chunk.is_empty() {
                let n = chunk.len().min(BLOCK - buffer.len());
                buffer.extend_from_slice(&chunk.split_to(n));
                if buffer.len() == BLOCK {
                    // Await each write before taking another block. During
                    // cancellation exactly one owner drops the staging file.
                    (staged, buffer) = blocking(move || {
                        staged.append(&buffer)?;
                        buffer.clear();
                        Ok((staged, buffer))
                    })
                    .await?;
                }
            }
        }
        if !buffer.is_empty() {
            staged = blocking(move || {
                staged.append(&buffer)?;
                Ok(staged)
            })
            .await?;
        }
        Ok(staged)
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ArtifactStoreError> + Send + 'static,
) -> ApiResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| ApiError::internal_error())?
        .map_err(|error| store_error(&error))
}
