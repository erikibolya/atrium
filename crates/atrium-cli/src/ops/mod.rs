//! Ops backup/restore CLI commands (P7-03).
//!
//! Secrets (database URLs) are only read from environment variables named by `--*-env` options;
//! raw `--database-url`/`--admin-database-url` arguments are rejected. Output is JSON-safe counts,
//! hashes and issue codes and never includes credentials, absolute host paths or artifact bytes.

mod backup;

use crate::CliError;

/// Runs an `atrium-cli ops ...` command. Returns the process exit code on stdout-success paths.
///
/// # Errors
///
/// Returns a [`CliError`] for usage/configuration/tool-blocked failures.
pub(crate) fn run_ops(args: &[String], json_output: bool) -> Result<u8, CliError> {
    let sub = args
        .first()
        .map(String::as_str)
        .ok_or_else(|| CliError::usage("ops requires backup create|verify|restore-drill"))?;
    if sub != "backup" {
        return Err(CliError::usage(format!("unknown ops subcommand: {sub}")));
    }
    let rest = &args[1..];
    let action = rest
        .first()
        .map(String::as_str)
        .ok_or_else(|| CliError::usage("ops backup requires create|verify|restore-drill"))?;
    match action {
        "create" => backup::cmd_create(&rest[1..], json_output),
        "verify" => backup::cmd_verify(&rest[1..], json_output),
        "restore-drill" => backup::cmd_restore_drill(&rest[1..], json_output),
        other => Err(CliError::usage(format!(
            "unknown ops backup subcommand: {other}"
        ))),
    }
}
