//! Task-scoped read-only remediation chat contracts (P9-13).
//!
//! A conversation is task-scoped (and linked to the latest run when one exists), never mutates
//! the task, run or loop, and is persisted with author/kind/timestamps. The seeded `Context`
//! message carries bounded/redacted task, failure and run evidence.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ids::{ProjectId, RemediationChatId, RemediationChatMessageId, RunId, TaskId};
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue};

/// Maximum characters accepted in one human chat message.
pub const MAX_REMEDIATION_CHAT_MESSAGE_CHARS: usize = 4_000;
/// Maximum characters stored in the seeded context message.
pub const MAX_REMEDIATION_CHAT_CONTEXT_CHARS: usize = 4_000;
/// Maximum characters stored in one agent answer.
pub const MAX_REMEDIATION_CHAT_ANSWER_CHARS: usize = 4_000;

/// Conversation status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RemediationChatStatus {
    /// Ready for the next human message.
    Active,
    /// The configured provider is answering; a second message is refused until it returns.
    Waiting,
    /// Conversation finished; a new conversation can be started on the same task.
    Closed,
    /// The last exchange failed (provider unavailable/invalid); the history is preserved and the
    /// human may retry with a new message.
    Unavailable,
}

impl RemediationChatStatus {
    /// Stable wire value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Waiting => "waiting",
            Self::Closed => "closed",
            Self::Unavailable => "unavailable",
        }
    }

    /// Parses a stored wire value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "waiting" => Some(Self::Waiting),
            "closed" => Some(Self::Closed),
            "unavailable" => Some(Self::Unavailable),
            _ => None,
        }
    }
}

/// Message author.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RemediationChatAuthor {
    /// Project member who sent the message.
    Human,
    /// Configured native provider answer.
    Agent,
    /// Seeded context or lifecycle notice.
    System,
}

impl RemediationChatAuthor {
    /// Stable wire value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Agent => "agent",
            Self::System => "system",
        }
    }

    /// Parses a stored wire value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "human" => Some(Self::Human),
            "agent" => Some(Self::Agent),
            "system" => Some(Self::System),
            _ => None,
        }
    }
}

/// Message kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RemediationChatMessageKind {
    /// Automatically seeded task and evidence context.
    Context,
    /// Human question or agent answer.
    Message,
    /// Lifecycle/provider notice.
    Notice,
}

impl RemediationChatMessageKind {
    /// Stable wire value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Context => "context",
            Self::Message => "message",
            Self::Notice => "notice",
        }
    }

    /// Parses a stored wire value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "context" => Some(Self::Context),
            "message" => Some(Self::Message),
            "notice" => Some(Self::Notice),
            _ => None,
        }
    }
}

/// One persisted chat message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RemediationChatMessageView {
    /// Message id.
    pub id: RemediationChatMessageId,
    /// Author.
    pub author: RemediationChatAuthor,
    /// Message kind.
    pub kind: RemediationChatMessageKind,
    /// Redacted, bounded content.
    pub content: String,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Persisted task-scoped conversation with messages ordered oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RemediationChatView {
    /// Conversation id.
    pub id: RemediationChatId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Owning task.
    pub task_id: TaskId,
    /// Latest run whose evidence seeded the conversation, when one exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    /// Conversation status.
    pub status: RemediationChatStatus,
    /// Persisted messages ordered oldest first.
    pub messages: Vec<RemediationChatMessageView>,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
    /// Close timestamp when status is closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed_at: Option<Timestamp>,
}

/// `POST .../remediation-chat` optional body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RemediationChatOpenRequest {
    /// When true, close the current non-closed conversation and seed a fresh one.
    #[serde(default)]
    pub new: bool,
}

/// `POST .../remediation-chat/{chat_id}/messages` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RemediationChatSendRequest {
    /// Human message text (1..=4000 chars; secrets are redacted before persistence).
    pub message: String,
}

impl Validate for RemediationChatSendRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        let trimmed = self.message.trim();
        let chars = trimmed.chars().count();
        if chars == 0 {
            issues.push(ValidationIssue::body(
                "/message",
                "required",
                "Message must not be empty.",
            ));
        } else if chars > MAX_REMEDIATION_CHAT_MESSAGE_CHARS {
            issues.push(ValidationIssue::body(
                "/message",
                "too_long",
                "Message is too long.",
            ));
        }
        if trimmed
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
        {
            issues.push(ValidationIssue::body(
                "/message",
                "invalid_value",
                "Message contains unsupported control characters.",
            ));
        }
        issues
    }
}
