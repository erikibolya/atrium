//! Short-lived probes attached to authenticated, already started runtimes.
//! The worker has no shared server on the default port between commands.

use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use atrium_contracts::worker::WorkerOpenCodeLive;
use tokio::task::JoinHandle;

use crate::opencode::OpenCodeRuntime;

type Reading = Mutex<Option<WorkerOpenCodeLive>>;

#[derive(Default)]
pub(super) struct Probes(Mutex<Vec<Weak<Reading>>>);

/// Dropping the prompt future (including on cancellation) retires the reading immediately.
pub(crate) struct Probe {
    _reading: Arc<Reading>,
    task: JoinHandle<()>,
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Probes {
    pub(super) fn track(&self, runtime: Arc<dyn OpenCodeRuntime>, interval: Duration) -> Probe {
        let reading = Arc::new(Mutex::new(None));
        let target = Arc::downgrade(&reading);
        if let Ok(mut probes) = self.0.lock() {
            probes.retain(|probe| probe.strong_count() > 0);
            probes.push(target.clone());
        }
        let task = tokio::spawn(async move {
            loop {
                let result =
                    tokio::time::timeout(Duration::from_secs(3), runtime.probe_active()).await;
                let value = match result {
                    Ok(None) => return,
                    Ok(Some(value)) => value,
                    Err(_) => WorkerOpenCodeLive {
                        online: false,
                        message: "OpenCode health probe timed out.".to_owned(),
                        version: None,
                        sessions: Vec::new(),
                        probed_at: crate::protocol::timestamp_now(),
                    },
                };
                if let Some(slot) = target.upgrade()
                    && let Ok(mut slot) = slot.lock()
                {
                    *slot = Some(value);
                } else {
                    return;
                }
                tokio::time::sleep(interval.max(Duration::from_secs(1))).await;
            }
        });
        Probe {
            _reading: reading,
            task,
        }
    }

    pub(super) fn snapshot(&self) -> Option<WorkerOpenCodeLive> {
        let mut probes = self.0.lock().ok()?;
        probes.retain(|entry| entry.strong_count() > 0);
        let mut readings = probes
            .iter()
            .filter_map(|entry| entry.upgrade()?.lock().ok()?.clone());
        let mut summary = readings.next()?;
        for mut other in readings {
            if other.online && !summary.online {
                std::mem::swap(&mut other, &mut summary);
            }
            if other.online {
                summary.sessions.extend(other.sessions);
                summary.sessions.truncate(16);
            }
        }
        Some(summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opencode::{FakeOpenCodeServer, FakeServerConfig, OpenCodeClient, OpenCodeConfig};

    #[tokio::test]
    async fn concurrent_session_probes_use_their_own_authenticated_ports_and_retire_on_drop() {
        let probes = Probes::default();
        let mut servers = Vec::new();
        let mut guards = Vec::new();
        for id in ["ses_alpha", "ses_beta"] {
            let credential = format!("fixture-auth-for-{id}");
            let server = FakeOpenCodeServer::start(FakeServerConfig {
                session_id: id.to_owned(),
                expected_basic_auth: Some(("opencode".to_owned(), credential.clone())),
                ..FakeServerConfig::default()
            })
            .await
            .unwrap();
            let config =
                OpenCodeConfig::new(server.base_url()).with_basic_auth("opencode", credential);
            let client = Arc::new(OpenCodeClient::new(config).unwrap());
            guards.push(probes.track(client, Duration::from_secs(30)));
            servers.push(server);
        }
        let both = tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                if let Some(value) = probes.snapshot().filter(|v| v.sessions.len() == 2) {
                    return value;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("two active sessions on distinct ports");
        assert!(both.online);
        assert_eq!(both.sessions[0].session_id, "ses_alpha");
        assert_eq!(both.sessions[1].session_id, "ses_beta");
        guards.pop();
        assert_eq!(probes.snapshot().unwrap().sessions, both.sessions[..1]);
        drop(guards);
        assert_eq!(probes.snapshot(), None);
        drop(servers);
    }
}
