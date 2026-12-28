//! Project streams carry revision and field names. Settings, repository details,
//! deletion receipts and the identity of a replacement stay out of these events.

use atrium_contracts::events::KnownEventType;
use serde_json::json;
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::error::ApiResult;
use crate::queue::{NewEvent, QueueActor, append_event_in_tx};

pub(crate) enum ProjectChange<'a> {
    Created,
    Updated(&'a [&'a str]),
    Archived,
    Restored,
    Deleted,
    PermanentlyDeleted,
}

impl ProjectChange<'_> {
    pub(crate) async fn record(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        actor: Uuid,
        project: Uuid,
        revision: u64,
        now: OffsetDateTime,
    ) -> ApiResult<()> {
        let (kind, payload) = match self {
            Self::Created => (KnownEventType::ProjectCreated, json!({"status":"active"})),
            Self::Updated(fields) => (
                KnownEventType::ProjectUpdated,
                json!({"changed_fields": fields}),
            ),
            Self::Archived => (
                KnownEventType::ProjectArchived,
                json!({"status":"archived"}),
            ),
            Self::Restored => (KnownEventType::ProjectRestored, json!({"status":"active"})),
            Self::Deleted => (
                KnownEventType::ProjectDeleted,
                json!({"changed_fields":["deleted_at"]}),
            ),
            Self::PermanentlyDeleted => (
                KnownEventType::ProjectPermanentlyDeleted,
                json!({"changed_fields":["permanently_deleted_at"]}),
            ),
        };
        let event = NewEvent::new(
            kind.as_str(),
            Some(project),
            QueueActor::User(actor),
            payload,
            now,
        )
        .with_resource("project", project.to_string(), Some(revision));
        append_event_in_tx(tx, &event).await?;
        Ok(())
    }
}
