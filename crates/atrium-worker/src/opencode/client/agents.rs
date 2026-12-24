//! Resolve Atrium role defaults separately from `OpenCode`'s per-location agent IDs.
use super::{
    CancelToken, CreateSessionRequest, Duration, OpenCodeClient, OpenCodeError, OpenCodeResult,
    TokioInstant,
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

fn choose(
    catalog: &[Agent],
    requested: &str,
    role: &str,
    read_only: bool,
    worker_agent: Option<&str>,
) -> OpenCodeResult<Option<String>> {
    if let Some(agent) = catalog.iter().find(|a| a.id == requested) {
        return if agent.selectable() {
            Ok(Some(agent.id.clone()))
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
        Some(id) if catalog.iter().any(|a| a.id == id && a.selectable()) => Ok(Some(id.to_owned())),
        Some(_) => Err(unavailable()),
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
        let Some(requested) = request.agent.as_deref() else {
            return Ok(None);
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
        // OpenCode 2.5.1 can report healthy, then an empty catalog, then
        // built-ins, before loading configured agents. Give the location time
        // to register its own names. Never cache a catalog across worktrees.
        let mut registered_at = None;
        loop {
            if cancel.is_cancelled() {
                return Err(OpenCodeError::cancelled("agent preflight"));
            }
            let response = tokio::time::timeout_at(
                deadline,
                self.get_json_value("agent catalog", &path, timeout, cancel),
            )
            .await
            .map_err(|_| OpenCodeError::timeout("agent preflight", timeout))??;
            let AgentCatalog { data: agents } = serde_json::from_value(response)
                .map_err(|_| OpenCodeError::protocol("agent catalog", "Malformed agent list"))?;
            if agents.iter().any(Agent::selectable) {
                let ready = registered_at.get_or_insert_with(TokioInstant::now);
                if agents.iter().any(|a| a.id == requested)
                    || ready.elapsed() >= Duration::from_millis(600)
                {
                    return choose(
                        &agents,
                        requested,
                        role,
                        read_only,
                        self.resolved.config.agent.as_deref(),
                    );
                }
            }
            if TokioInstant::now() >= deadline {
                return Err(OpenCodeError::timeout("agent preflight", timeout));
            }
            tokio::time::sleep_until(
                deadline.min(TokioInstant::now() + Duration::from_millis(100)),
            )
            .await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_or_child_only_agent_does_not_authorize_another_profile() {
        let mut agent = Agent {
            id: "programmer".into(),
            mode: "subagent".into(),
            hidden: false,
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
                .as_deref(),
            Some("build")
        );
    }
}
