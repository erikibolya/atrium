//! Validate the same evidence for the initial transition and every replay.
//! Only the normalized, redacted form may reach the row, events or audit.

use super::{UpdateError, UpdateJobRow, UpdateJobStatus, ValidationIssue, WorkerUpdateStateReport};
use atrium_core::redaction::RedactionConfig;

impl UpdateJobRow {
    pub(super) fn check_report(
        &self,
        report: &WorkerUpdateStateReport,
    ) -> Result<WorkerUpdateStateReport, UpdateError> {
        if self.attempt != report.attempt {
            return Err(UpdateError::Conflict("The update was delivered again."));
        }
        let status = report.status;
        if self.status.transition(status).is_err() {
            return Err(UpdateError::Conflict(
                "Invalid update job state transition.",
            ));
        }
        let install = matches!(
            status,
            UpdateJobStatus::Installed | UpdateJobStatus::Restarted
        );
        if (!install
            && (report.installed_version.is_some()
                || report.drained.is_some()
                || report.restart_scheduled.is_some()))
            || (status != UpdateJobStatus::Failed
                && (report.error_code.is_some() || report.error_message.is_some()))
        {
            return Err(UpdateError::Conflict(
                "Unexpected evidence for this update state.",
            ));
        }

        let mut evidence = report.clone();
        if install {
            // The installation acknowledgement authorizes the worker to ask
            // for a restart. Never infer that handoff from an earlier report.
            if report.restart_scheduled != Some(status == UpdateJobStatus::Restarted) {
                return Err(UpdateError::Conflict(
                    "The restart flag must match the reported update state.",
                ));
            }
            if status == UpdateJobStatus::Restarted {
                // Inherit only previously committed installation evidence.
                if self.installed_version.as_deref() != Some(&self.target_version)
                    || self.drained != Some(true)
                {
                    return Err(UpdateError::Conflict(
                        "The installation has not been confirmed.",
                    ));
                }
                evidence
                    .installed_version
                    .get_or_insert_with(|| self.target_version.clone());
                evidence.drained = report.drained.or(self.drained);
            }
            if evidence.drained != Some(true) {
                return Err(UpdateError::Conflict("Worker has not drained."));
            }
            let version = evidence.installed_version.as_deref();
            if version != Some(&self.target_version) {
                if status == self.status {
                    return Err(UpdateError::Conflict("The installed version differs."));
                }
                return Err(UpdateError::Validation(vec![ValidationIssue::body(
                    "/installed_version",
                    if version.is_some() {
                        "invalid_value"
                    } else {
                        "required"
                    },
                    "Installed version must equal the signed target version.",
                )]));
            }
            evidence.installed_version = Some(self.target_version.clone());
        } else if status == UpdateJobStatus::Failed {
            let redaction = RedactionConfig::default().with_max_chars(1000);
            let code = report.error_code.as_deref().unwrap_or("update_failed");
            // These codes require the corresponding system or user action.
            if matches!(code, "operator_abandoned" | "worker_revoked")
                || redaction.redact_text(code) != code
            {
                return Err(UpdateError::Conflict("Invalid update failure code."));
            }
            evidence.error_code = Some(code.to_owned());
            evidence.error_message = Some(
                redaction.redact_text(report.error_message.as_deref().unwrap_or("Update failed.")),
            );
            // A failed handoff must retain the successful installation record.
            evidence
                .installed_version
                .clone_from(&self.installed_version);
            evidence.drained = self.drained;
            evidence.restart_scheduled = self.restart_scheduled;
        }
        if status == self.status
            && (evidence.installed_version != self.installed_version
                || evidence.drained != self.drained
                || evidence.restart_scheduled != self.restart_scheduled
                || evidence.error_code != self.last_error_code
                || evidence.error_message != self.last_error_message)
        {
            return Err(UpdateError::Conflict(
                "The committed update evidence differs.",
            ));
        }
        Ok(evidence)
    }
}
