//! Metadata that must survive a size-limited run receipt. The server settles
//! phase counters from agent.stats and checks all three copies of a failure
//! before it can conclude that no model session started.

use atrium_contracts::worker::ReviewDiagnosis;
use atrium_core::redaction::TRUNCATION_SUFFIX;
use serde_json::{Map, Value};

fn usage_fields(usage: &mut Map<String, Value>) {
    usage.retain(|name, value| {
        let valid = match name.as_str() {
            "input_tokens" | "output_tokens" | "cost_micros" => value.is_u64(),
            "cost_known" | "tokens_known" | "input_tokens_known" | "output_tokens_known" => {
                value.is_boolean()
            }
            _ => return false,
        };
        if !valid {
            *value = Value::Null;
        }
        true
    });
}

fn billed_phases(phases: &mut Map<String, Value>) {
    phases.retain(|phase, value| {
        let Some(usage) = value.as_object_mut() else {
            return false;
        };
        if !matches!(phase.as_str(), "agent" | "reviewer") {
            return false;
        }
        // An empty phase object means a call with unknown counters. Dropping
        // the phase would let legacy aggregate totals stand in for that call.
        usage_fields(usage);
        true
    });
}

pub(super) fn sanitize_ai_usage_metadata(stats: &mut Map<String, Value>) {
    if let Some(phases) = stats.get_mut("ai_usage").and_then(Value::as_object_mut) {
        billed_phases(phases);
        if !phases.is_empty() {
            return;
        }
    }
    stats.remove("ai_usage");
}

fn session_id(value: &mut Value) {
    if !value.is_null() && !value.as_str().is_some_and(|id| id.len() <= 512) {
        // Preserve the presence of the session without inventing a shorter ID.
        *value = Value::from(TRUNCATION_SUFFIX);
    }
}

pub(super) fn retain_failure_evidence(details: &mut Map<String, Value>) {
    details.retain(|key, value| {
        match key.as_str() {
            "model_session_started" if value.is_boolean() => {}
            "reviewer_attempts" if value.is_u64() => {}
            "model_session_started" | "reviewer_attempts" => *value = Value::Null,
            "session_id" | "reviewer_session_id" => session_id(value),
            "reviewer_session_ids" => {
                if let Some(ids) = value.as_array_mut() {
                    if ids.len() > 8 {
                        ids.truncate(8);
                        ids.push(Value::from(TRUNCATION_SUFFIX));
                    }
                    ids.iter_mut().for_each(session_id);
                } else {
                    // Only an explicit empty array confirms no sessions.
                    *value = Value::Null;
                }
            }
            "usage" | "ai_usage" => {
                if let Some(fields) = value.as_object_mut() {
                    if key == "usage" {
                        usage_fields(fields);
                    } else {
                        billed_phases(fields);
                    }
                } else if !value.is_null() {
                    *value = Value::Object(Map::new());
                }
            }
            "stage" | "phase" | "role" | "role_key" | "timeout_stage" | "reservation_gate" => {
                return value.as_str().is_some_and(|s| s.len() <= 64);
            }
            "provider_auth_required" => return value.is_boolean(),
            "timeout_ms" | "findings_count" => return value.is_u64(),
            "review_diagnosis" => return ReviewDiagnosis::parse(&value.to_string()).is_some(),
            // Never derive a configuration error from free text or a clipped code.
            "configuration_error_code" | "opencode_error_code" => {
                return value.as_str().is_some_and(|code| {
                    code.len() <= 128 && atrium_core::is_configuration_agent_error_code(code)
                });
            }
            _ => return false,
        }
        true
    });
}
