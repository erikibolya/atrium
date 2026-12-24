//! Environment Management (AT-S16): project-scoped alpha/beta/production/custom environments,
//! immutable beta candidate manifests, durable provider-confirmed deployments, rollback and
//! production-only explicit human approval.
//!
//! # Routes (mounted by [`crate::build_router`])
//!
//! - `GET|POST /api/v1/projects/{project_id}/environments`
//! - `GET|PATCH|DELETE /api/v1/projects/{project_id}/environments/{environment_id}`
//! - `GET|POST /api/v1/projects/{project_id}/environments/{environment_id}/deployments`
//! - `POST /api/v1/projects/{project_id}/environments/{environment_id}/deployments/{deployment_id}/refresh`
//! - `POST /api/v1/projects/{project_id}/environments/{environment_id}/deployments/{deployment_id}/cancel`
//! - `GET /api/v1/projects/{project_id}/environments/{environment_id}/events`
//! - `POST /api/v1/projects/{project_id}/environments/{environment_id}/rollback`
//! - `POST /api/v1/projects/{project_id}/environments/{environment_id}/production-deployments`
//! - `GET /api/v1/projects/{project_id}/environments/{environment_id}/production-target`
//! - `GET|POST /api/v1/projects/{project_id}/environment-candidates`
//! - `POST /api/v1/projects/{project_id}/environments/{environment_id}/candidates/{candidate_id}/promote`
//! - `GET|POST /api/v1/projects/{project_id}/environment-secret-bindings`
//! - `DELETE /api/v1/projects/{project_id}/environment-secret-bindings/{binding_id}`
//! - `GET /api/v1/tasks/{task_id}/deployments`
//!
//! Authorization uses [`crate::authz::Capability::EnvironmentRead`] / `EnvironmentDeploy` /
//! `EnvironmentApprove` / `EnvironmentManage` (viewer/tester read-only, member deploy/candidates,
//! manager approve/manage, global owner/admin all). Agent/worker tokens are rejected globally.

pub mod error;
mod handlers;
pub mod provider;
pub mod reconcile;
pub(crate) mod service;

pub use error::EnvironmentError;
pub use handlers::{ENVIRONMENT_READ_SCOPES, router};
pub use provider::{
    DeploymentProvider, EnvSecretResolver, EnvironmentProviderRegistry, FakeProvider,
    GenericWebhookProvider, GiteaActionsProvider, HttpRequestTemplate, MapSecretResolver,
    ProviderDeploymentRequest, ProviderDispatch, ProviderError, ProviderFuture,
    ProviderHttpResponse, ProviderHttpTransport, ProviderReportedStatus, ProviderSecretBinding,
    ProviderSecretBindingRequirement, ProviderSecretResolver, ProviderStatusReport,
    ReqwestHttpTransport, WatchtowerAlphaFixture, canonical_provider_name,
    provider_secret_binding_requirements, provider_secret_bindings_cover, sanitize_provider_url,
};
pub use reconcile::{
    ENVIRONMENT_RECONCILE_INTERVAL_ENV, parse_reconcile_interval, reconcile_interval_from_env,
    reconcile_once, spawn_reconciliation_loop, spawn_reconciliation_loop_with_interval,
};
pub use service::{EnvironmentReconciliationReport, reconcile_environment_deployments_once};
