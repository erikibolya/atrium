//! Project team read models shared by the HTTP service and `OpenAPI` export.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::time::Timestamp;

/// Team read model returned by team endpoints.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TeamView {
    /// Team id.
    pub id: Uuid,
    /// Owning project id.
    pub project_id: Uuid,
    /// Display name.
    pub name: String,
    /// Stable slug.
    pub slug: String,
    /// Lowercase `#rrggbb` color.
    pub color: String,
    /// Icon token.
    pub icon: String,
    /// Optional description.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", default)]
    pub description: Option<String>,
    /// Preset token.
    pub preset: String,
    /// True for the single default team.
    pub is_default: bool,
    /// Archive timestamp when archived.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Timestamp", default)]
    pub archived_at: Option<Timestamp>,
    /// Optimistic concurrency revision.
    pub revision: u64,
    /// Usage counts for the team.
    pub counts: TeamCountsView,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Team usage counters.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema)]
pub struct TeamCountsView {
    /// All agents in the team.
    pub agents: u64,
    /// Enabled agents in the team.
    pub active_agents: u64,
    /// Non-deleted tasks in the team.
    pub tasks: u64,
    /// Roles scoped to the team.
    pub roles: u64,
    /// Boosts targeting the team.
    pub boosts: u64,
}

/// Cursor page of teams.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TeamPage {
    /// Team items in newest-first order.
    pub items: Vec<TeamView>,
    /// Opaque cursor for the next page.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", default)]
    pub next_cursor: Option<String>,
    /// True when more items exist beyond this page.
    pub has_more: bool,
}
