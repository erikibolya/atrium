//! Resolve Atrium role defaults separately from `OpenCode`'s per-location agent IDs.
use super::{
    CancelToken, CreateSessionRequest, Duration, OpenCodeClient, OpenCodeError, OpenCodeResult,
    TokioInstant, Value, reviewer,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct AgentCatalog {
    data: Vec<Agent>,
}

#[derive(Deserialize)]
struct Agent {
    id: String,
    mode: String,
    hidden: bool,
    #[serde(default)]
    permissions: Value,
}

impl Agent {
    fn selectable(&self) -> bool {
        !self.hidden && matches!(self.mode.as_str(), "primary" | "all")
    }
}

fn unavailable() -> OpenCodeError {
    OpenCodeError::config(
        "The configured OpenCode agent is unavailable as a primary agent in this worktree. Check the role's agent name and project configuration. No prompt was sent.",
    )
}

fn choose<'a>(
    catalog: &'a [Agent],
    requested: &str,
    role: &str,
    read_only: bool,
    worker_agent: Option<&str>,
) -> OpenCodeResult<Option<&'a Agent>> {
    if let Some(agent) = catalog.iter().find(|a| a.id == requested) {
        return if agent.selectable() {
            Ok(Some(agent))
        } else {
            Err(unavailable())
        };
    }
    // The seeded names are Atrium roles. A distinct name is an explicit
    // runtime selection; it must never silently become another agent.
    if atrium_core::roles::role_definition(role).is_none_or(|r| r.agent_name != requested) {
        return Err(unavailable());
    }
    let target = if read_only {
        Some("plan")
    } else {
        worker_agent
    };
    match target {
        Some(id) => catalog
            .iter()
            .find(|a| a.id == id && a.selectable())
            .map(Some)
            .ok_or_else(unavailable),
        // Let OpenCode apply the project's own default agent and permissions.
        None => Ok(None),
    }
}

impl OpenCodeClient {
    pub(super) async fn location_agent(
        &self,
        request: &CreateSessionRequest,
        role: &str,
        read_only: bool,
        cancel: &CancelToken,
    ) -> OpenCodeResult<Option<String>> {
        let review = read_only && matches!(role, "reviewer" | "orchestrator");
        let requested = match request.agent.as_deref() {
            Some(requested) => requested,
            None if review => role,
            None => return Ok(None),
        };
        let directory = request
            .working_directory
            .to_str()
            .ok_or_else(|| OpenCodeError::config("working directory must be valid UTF-8"))?;
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("location[directory]", directory)
            .finish();
        let path = format!("/api/agent?{query}");
        let timeout = self
            .resolved
            .config
            .request_timeout
            .min(Duration::from_secs(8));
        let deadline = TokioInstant::now() + timeout;
        let canonical = atrium_core::roles::role_definition(role)
            .is_some_and(|definition| definition.agent_name == requested);
        // OpenCode 2.5.1 can report healthy, then an empty catalog, then
        // built-ins, before loading configured agents. Only a canonical role
        // may resolve to a built-in. Give explicit names the full lookup
        // budget, stopping on the last read before the next poll is due.
        let mut registered_at = None;
        let mut missing_custom = false;
        while !cancel.is_cancelled() && TokioInstant::now() < deadline {
            let Ok(response) = tokio::time::timeout_at(
                deadline,
                self.get_json_value("agent catalog", &path, timeout, cancel),
            )
            .await
            else {
                break;
            };
            let AgentCatalog { data: agents } = serde_json::from_value(response?)
                .map_err(|_| OpenCodeError::protocol("agent catalog", "Malformed agent list"))?;
            let available = agents.iter().any(Agent::selectable);
            let listed = agents.iter().any(|a| a.id == requested);
            missing_custom = !canonical && available && !listed;
            if available {
                let ready = registered_at.get_or_insert_with(TokioInstant::now);
                if listed
                    || (canonical && ready.elapsed() >= Duration::from_secs(2))
                    || deadline.saturating_duration_since(TokioInstant::now())
                        <= Duration::from_millis(100)
                {
                    let selected = choose(
                        &agents,
                        requested,
                        role,
                        read_only,
                        self.resolved.config.agent.as_deref(),
                    )?;
                    if review {
                        let profile = selected.ok_or_else(reviewer::unavailable)?;
                        self.bind_review(request, &profile.id, &profile.permissions)?;
                    }
                    return Ok(selected.map(|agent| agent.id.clone()));
                }
            }
            tokio::time::sleep_until(
                deadline.min(TokioInstant::now() + Duration::from_millis(100)),
            )
            .await;
        }
        // A poll interrupted by the overall deadline cannot erase a completed
        // negative lookup. Never select an agent or bind permissions from stale data.
        if cancel.is_cancelled() {
            Err(OpenCodeError::cancelled("agent preflight"))
        } else if missing_custom {
            Err(unavailable())
        } else {
            Err(OpenCodeError::timeout("agent preflight", timeout))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stalled_last_read_cannot_turn_a_missing_custom_agent_into_an_outage() {
        use crate::opencode::{
            FakeOpenCodeServer, FakeServerConfig, OpenCodeConfig, OpenCodeRuntime,
        };
        for (complete, requested) in [
            (0, "unknown-build"),
            (1, "programmer"),
            (1, "unknown-build"),
        ] {
            let server = FakeOpenCodeServer::start(FakeServerConfig {
                version: "2.5.1".into(),
                stall_agents_after: Some(complete),
                ..Default::default()
            })
            .await
            .unwrap();
            let client = OpenCodeClient::new(
                OpenCodeConfig::new(server.base_url()).with_request_timeout(Duration::from_secs(1)),
            )
            .unwrap();
            let request = CreateSessionRequest {
                working_directory: "/fixture".into(),
                title: "build".into(),
                agent: Some(requested.into()),
                model: None,
            };
            let error = client
                .resolve_role_agent(&request, "programmer", false, &CancelToken::new())
                .await
                .unwrap_err();
            let requests = server.requests();
            assert_eq!(
                requests
                    .iter()
                    .filter(|r| r.path.starts_with("/api/agent?"))
                    .count(),
                complete + 1
            );
            assert!(requests.iter().all(|r| r.method == "GET"));
            if complete == 0 || requested == "programmer" {
                assert!(matches!(error, OpenCodeError::Timeout { .. }), "{error}");
            } else {
                assert!(matches!(error, OpenCodeError::Config { .. }), "{error}");
            }
        }
    }

    #[tokio::test]
    async fn cold_location_can_register_a_custom_reviewer_after_the_builtins() {
        use crate::opencode::{
            FakeOpenCodeServer, FakeServerConfig, OpenCodeConfig, OpenCodeRuntime,
        };
        let server = FakeOpenCodeServer::start(FakeServerConfig {
            version: "2.5.1".into(),
            primary_agents: vec!["build".into(), "plan".into(), "custom-review".into()],
            builtin_only_reads: 9,
            ..Default::default()
        })
        .await
        .unwrap();
        let client = OpenCodeClient::new(OpenCodeConfig::new(server.base_url())).unwrap();
        let cancel = CancelToken::new();
        let request = CreateSessionRequest {
            working_directory: "/fixture".into(),
            title: "review".into(),
            agent: Some("custom-review".into()),
            model: None,
        };
        let agent = client
            .resolve_role_agent(&request, "reviewer", true, &cancel)
            .await
            .unwrap();
        assert_eq!(agent.as_deref(), Some("custom-review"));
        client.create_session(&request, &cancel).await.unwrap();
        let body = server.request_body_ending_with("/api/session").unwrap();
        let created: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(created["permissions"][0]["effect"], "deny");
        assert!(server.request_body_ending_with("/prompt").is_none());
    }

    #[test]
    fn disabled_or_child_only_agent_does_not_authorize_another_profile() {
        let mut agent = Agent {
            id: "programmer".into(),
            mode: "subagent".into(),
            hidden: false,
            permissions: Value::Null,
        };
        assert!(
            choose(
                std::slice::from_ref(&agent),
                "programmer",
                "programmer",
                false,
                None
            )
            .is_err()
        );
        agent.mode = "primary".into();
        agent.hidden = true;
        assert!(choose(&[agent], "programmer", "programmer", false, None).is_err());
        let build = Agent {
            id: "build".into(),
            mode: "primary".into(),
            hidden: false,
            permissions: Value::Null,
        };
        assert!(
            choose(
                std::slice::from_ref(&build),
                "reviewer",
                "reviewer",
                true,
                Some("build")
            )
            .is_err()
        );
        assert_eq!(
            choose(&[build], "programmer", "programmer", false, Some("build"))
                .unwrap()
                .map(|agent| agent.id.as_str()),
            Some("build")
        );
    }
}
