//! V2 session permissions take precedence over the selected agent's rules.
//! Grant only local inspection, retaining the profile's ordered restrictions.
use super::{
    CancelToken, CreateSessionRequest, OpenCodeClient, OpenCodeError, OpenCodeResult, Value,
    data_object, encode_path_segment, json,
};

const INSPECTION: [&str; 3] = ["read", "glob", "grep"];

pub(super) fn unavailable() -> OpenCodeError {
    OpenCodeError::config(
        "OpenCode could not confirm the read-only reviewer permissions. No review prompt was sent.",
    )
}

pub(super) fn permission_error(error: OpenCodeError) -> OpenCodeError {
    match error {
        OpenCodeError::HttpStatus {
            status: 400 | 404 | 405 | 409 | 422 | 501,
            ..
        } => unavailable(),
        other => other,
    }
}

fn inspection_rules(profile: &Value) -> OpenCodeResult<Value> {
    let profile = profile.as_array().ok_or_else(unavailable)?;
    let mut rules = vec![json!({"action":"*","resource":"*","effect":"deny"})];
    for rule in profile {
        let action = rule["action"].as_str().ok_or_else(unavailable)?;
        let resource = rule["resource"].as_str().ok_or_else(unavailable)?;
        match rule["effect"].as_str() {
            // Expand wildcard grants into literal safe actions. Never forward a
            // wildcard grant, even one scoped to a particular file or command.
            Some("allow") => {
                for safe in INSPECTION {
                    if action == "*" || action == safe {
                        rules.push(json!({"action":safe,"resource":resource,"effect":"allow"}));
                    }
                }
            }
            // No interactive approval in an unattended review. Keep wildcard
            // restrictions as well as exact ones (including .env protections).
            Some("ask" | "deny") => {
                rules.push(json!({"action":action,"resource":resource,"effect":"deny"}));
            }
            _ => return Err(unavailable()),
        }
    }
    Ok(Value::Array(rules))
}

/// The executor creates a client per phase. Bind the resolution to that exact
/// request: a competing create or retry must never consume the restriction.
#[derive(PartialEq)]
pub(super) struct Review {
    pub(super) request: CreateSessionRequest,
    pub(super) rules: Value,
}

impl OpenCodeClient {
    pub(super) fn bind_review(
        &self,
        request: &CreateSessionRequest,
        agent: &str,
        profile: &Value,
    ) -> OpenCodeResult<()> {
        let review = Review {
            request: CreateSessionRequest {
                agent: Some(agent.to_owned()),
                ..request.clone()
            },
            rules: inspection_rules(profile)?,
        };
        if let Err(other) = self.review.set(review)
            && self.review.get() != Some(&other)
        {
            return Err(unavailable());
        }
        Ok(())
    }

    pub(super) async fn verify_review(
        &self,
        review: &Review,
        id: &str,
        cancel: &CancelToken,
    ) -> OpenCodeResult<()> {
        let path = format!("/api/session/{}", encode_path_segment(id));
        let session = self
            .get_json_value(
                "verify reviewer permissions",
                &path,
                self.resolved.config.request_timeout,
                cancel,
            )
            .await
            .map_err(permission_error)?;
        let data = data_object(&session).ok_or_else(unavailable)?;
        // Last matching rule wins. Even one grant appended to the expected
        // policy can make a previously read-only session writable.
        if data.get("id").and_then(Value::as_str) != Some(id)
            || data.get("agent").and_then(Value::as_str) != review.request.agent.as_deref()
            || data.get("permissions") != Some(&review.rules)
        {
            return Err(unavailable());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opencode::{FakeOpenCodeServer, FakeServerConfig, OpenCodeConfig, OpenCodeRuntime};

    #[test]
    fn scoped_grants_and_exceptions_keep_their_order_without_granting_other_tools() {
        let profile = json!([
            {"action":"*","resource":"src/*","effect":"allow"},
            {"action":"read","resource":"*.env.*","effect":"ask"},
            {"action":"read","resource":"*.env.example","effect":"allow"},
            {"action":"grep","resource":"private/*","effect":"deny"},
            {"action":"read_*","resource":"*","effect":"allow"},
            {"action":"external_directory","resource":"*","effect":"allow"},
            {"action":"execute","resource":"*","effect":"allow"},
            {"action":"edit","resource":"*.md","effect":"allow"}
        ]);
        assert_eq!(
            inspection_rules(&profile).unwrap(),
            json!([
                {"action":"*","resource":"*","effect":"deny"},
                {"action":"read","resource":"src/*","effect":"allow"},
                {"action":"glob","resource":"src/*","effect":"allow"},
                {"action":"grep","resource":"src/*","effect":"allow"},
                {"action":"read","resource":"*.env.*","effect":"deny"},
                {"action":"read","resource":"*.env.example","effect":"allow"},
                {"action":"grep","resource":"private/*","effect":"deny"}
            ])
        );
        assert!(inspection_rules(&Value::Null).is_err());
        assert!(inspection_rules(&json!([{"action":"read","effect":"deny"}])).is_err());
    }

    #[tokio::test]
    async fn review_binding_cannot_be_consumed_or_replaced_by_another_request() {
        let server = FakeOpenCodeServer::start(FakeServerConfig::default())
            .await
            .unwrap();
        let client = OpenCodeClient::new(OpenCodeConfig::new(server.base_url())).unwrap();
        let cancel = CancelToken::new();
        let request = CreateSessionRequest {
            working_directory: "/fixture".into(),
            title: "ordinary title".into(),
            agent: Some("build".into()),
            model: None,
        };
        client
            .resolve_role_agent(&request, "reviewer", true, &cancel)
            .await
            .unwrap();
        let mut other = request.clone();
        other.working_directory = "/other".into();
        assert!(
            client
                .resolve_role_agent(&other, "reviewer", true, &cancel)
                .await
                .is_err()
        );
        assert!(client.create_session(&other, &cancel).await.is_err());
        for _ in 0..2 {
            client.create_session(&request, &cancel).await.unwrap();
        }
        let requests = server.requests();
        let creates: Vec<_> = requests
            .iter()
            .filter(|r| r.path == "/api/session")
            .collect();
        assert_eq!(creates.len(), 2);
        for create in creates {
            let body: Value = serde_json::from_str(&create.body).unwrap();
            assert_eq!(
                body["permissions"][0],
                json!({"action":"*","resource":"*","effect":"deny"})
            );
        }
    }

    #[tokio::test]
    async fn diagnosis_restricts_even_a_writable_profile_to_inspection() {
        let server = FakeOpenCodeServer::start(FakeServerConfig::default())
            .await
            .unwrap();
        let client = OpenCodeClient::new(OpenCodeConfig::new(server.base_url())).unwrap();
        let cancel = CancelToken::new();
        let request = CreateSessionRequest {
            working_directory: "/fixture".into(),
            title: "run:fixture:review_diagnosis".into(),
            agent: Some("build".into()),
            model: None,
        };
        client
            .resolve_role_agent(&request, "orchestrator", true, &cancel)
            .await
            .unwrap();
        client.create_session(&request, &cancel).await.unwrap();
        let requests = server.requests();
        let create = requests.iter().find(|r| r.path == "/api/session").unwrap();
        let body: Value = serde_json::from_str(&create.body).unwrap();
        let permissions = body["permissions"].as_array().unwrap();
        assert_eq!(
            permissions[0],
            json!({"action":"*","resource":"*","effect":"deny"})
        );
        assert!(
            permissions
                .iter()
                .filter(|p| p["effect"] == "allow")
                .all(|p| INSPECTION.contains(&p["action"].as_str().unwrap()))
        );
    }

    #[tokio::test]
    async fn unsupported_readback_fails_closed_and_an_outage_stays_infrastructure() {
        for status in [404, 503] {
            let server = FakeOpenCodeServer::start(FakeServerConfig {
                stats_error_status: Some(status),
                ..Default::default()
            })
            .await
            .unwrap();
            let client = OpenCodeClient::new(OpenCodeConfig::new(server.base_url())).unwrap();
            let cancel = CancelToken::new();
            let request = CreateSessionRequest {
                working_directory: "/fixture".into(),
                title: "review".into(),
                agent: Some("plan".into()),
                model: Some("anthropic/claude-test".into()),
            };
            client
                .resolve_role_agent(&request, "reviewer", true, &cancel)
                .await
                .unwrap();
            let error = client.create_session(&request, &cancel).await.unwrap_err();
            if status == 404 {
                assert!(matches!(error, OpenCodeError::Config { .. }));
            } else {
                assert!(matches!(
                    error,
                    OpenCodeError::HttpStatus { status: 503, .. }
                ));
                assert!(error.is_infrastructure());
            }
            assert_eq!(server.abort_count(), 1);
            assert!(server.request_body_ending_with("/prompt").is_none());
        }
    }
}
