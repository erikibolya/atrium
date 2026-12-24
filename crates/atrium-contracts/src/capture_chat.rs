//! Private capture discussions. The worker receives a bounded snapshot, never repository access.
use crate::ids::{CaptureId, ProjectId, WorkerId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Human-edited output. Only a completed draft turn may be referenced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApprovedDraft {
    /// Immutable draft source.
    pub turn_id: String,
    /// Reviewed text.
    pub documentation: String,
    /// Reviewed acceptance criteria.
    pub acceptance_criteria: String,
}

/// Request id is generated once per user action and reused on transport retry.
#[derive(Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "CaptureChatAsk")]
#[serde(deny_unknown_fields)]
pub struct Ask {
    /// Client UUID.
    pub request_id: uuid::Uuid,
    /// Plain text question.
    pub question: String,
    /// Request a documentation proposal.
    pub draft: bool,
}

/// Private history returned to the capture author, oldest first.
#[derive(Serialize, Deserialize, JsonSchema)]
pub struct CaptureConversation {
    /// Owning project.
    pub project_id: ProjectId,
    /// Image discussed in this thread.
    pub capture_id: CaptureId,
    /// Ordered questions and any permitted replies.
    pub turns: Vec<CaptureTurn>,
}

/// One visible turn. Authorization metadata stays on the server.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CaptureTurn {
    /// Reference for cancellation or reviewed intake.
    pub turn_id: uuid::Uuid,
    /// Author's text.
    pub question: String,
    /// Whether a proposal was requested.
    pub draft: bool,
    /// Current state.
    pub status: CaptureTurnStatus,
    /// Assistant answer when available.
    pub answer: Option<String>,
    /// Proposed documentation.
    pub documentation: Option<String>,
    /// Proposed acceptance criteria.
    pub acceptance_criteria: Option<String>,
}

/// Status in the conversation history or cancellation acknowledgement.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CaptureTurnStatus {
    /// Waiting for an eligible worker.
    Queued,
    /// Under an active lease.
    Running,
    /// A valid answer was stored.
    Completed,
    /// Cancellation acknowledged.
    Cancelled,
    /// Image unavailable or unsupported.
    UnsupportedImage,
    /// No eligible answer before timeout.
    Unavailable,
    /// Project budget exhausted.
    Budget,
    /// Invalid response fields.
    InvalidReply,
}

/// Acknowledgement from the author-only cancellation route.
#[derive(Serialize, Deserialize, JsonSchema)]
pub struct CaptureTurnCancelled {
    /// Affected turn.
    pub turn_id: uuid::Uuid,
    /// Cancellation state.
    pub status: CaptureTurnStatus,
}

/// A taskless worker queue claim.
#[derive(Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "CaptureChatClaim")]
#[serde(deny_unknown_fields)]
pub struct Claim {
    /// Bound worker.
    pub worker_id: WorkerId,
}

/// Only data for one inference. Never log the payload or lease.
#[derive(Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "CaptureChatJob")]
pub struct Job {
    /// Queue command.
    pub command_id: uuid::Uuid,
    /// Short-lived claim.
    pub lease_id: uuid::Uuid,
    /// Secret proof bound to this command, worker and lease.
    pub lease_token: String,
    /// Non-renewable server lease, in milliseconds. The worker counts from the claim request.
    pub lease_ttl_ms: u64,
    /// Untrusted JSON snapshot.
    pub context: serde_json::Value,
    /// Verified inline image.
    pub image: String,
    /// Produce a draft.
    pub draft: bool,
}

/// Structured response in the author's language.
#[derive(Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "CaptureChatReply")]
#[serde(deny_unknown_fields)]
pub struct Reply {
    /// Assistant message.
    pub answer: String,
    /// Proposed documentation.
    pub documentation: Option<String>,
    /// Proposed acceptance criteria.
    pub acceptance_criteria: Option<String>,
}

/// Observed usage for a single isolated session.
#[derive(Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "CaptureChatUsage")]
pub struct Usage {
    /// USD millionths.
    pub cost_micros: Option<u64>,
    /// Cost subtotal covers all observed steps.
    #[serde(default)]
    pub cost_complete: bool,
    /// Both token subtotals cover all observed steps.
    #[serde(default)]
    pub tokens_complete: bool,
    /// Input token count.
    pub tokens_in: Option<u64>,
    /// Output token count.
    pub tokens_out: Option<u64>,
}

/// Terminal fenced result.
#[derive(Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "CaptureChatCompletion")]
#[serde(deny_unknown_fields)]
pub struct Completion {
    /// Bound worker.
    pub worker_id: WorkerId,
    /// Queue command.
    pub command_id: uuid::Uuid,
    /// Short-lived claim.
    pub lease_id: uuid::Uuid,
    /// Secret proof bound to this command, worker and lease.
    pub lease_token: String,
    /// No reply on infrastructure or model error.
    pub reply: Option<Reply>,
    /// Provider rejected the attachment.
    pub unsupported_image: bool,
    /// Missing counters remain unknown; preserve partial subtotals.
    pub usage: Option<Usage>,
}
