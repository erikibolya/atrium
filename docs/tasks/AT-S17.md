# AT-S17 — Review recovery and external evidence

## Why production used 12

An anonymized deployment observation (2026-12-24, UTC) identifies the
running build as `00689302b30f59d80c6258086ce5550d6a323b45`, image ID
`sha256:acab46d13941bcd8b253667e5575913f0f4fe1b3b0c032c48a2930fed7b61c17`
(local image content digest). The image was built on Dec 23 at 14:13:32 and started at 14:14:29.
The supplied observation found no review-limit environment overrides.

| `policy_snapshot.limits.max_distinct_attempts` | Decisions | First through last observed (UTC) |
|---|---:|---|
| 4 | 130 | 2026-12-16 15:00:20 – 2026-12-23 14:14:08 |
| 12 | 162 | 2026-12-23 14:22:02 – 2026-12-24 08:49:25 |
| absent | 96 | synthetic `human_unblock` records |

Local source check: `git show 0068930 -- crates/atrium-core/src/review.rs`
changes `ReviewFeedbackLimits::DEFAULT` from `(1, 4, 2)` to `(1, 12, 2)`
and raises the progress extension cap from 10 to 24. `ReviewPolicyConfig::default`
uses that constant for the completion hook and human review. The hook's
`with_review_limits` is a programmatic test override. No environment override
is wired into that build. The observed change falls across the build rollout.
These historical observations come from the supplied record; verification here
used Git and local tests only.

## Recovery

`reset_signature_streak` restarts the consecutive repeat count. The synthetic
decision remains in history, preserves cumulative distinct signatures and
leaves the real findings available to the next prompt. A substantive human
decision still ends the automatic history. Progress can still receive +2
attempts through 24, within the signature and blocker limits.

Count one recovery per committed `task.unblocked` audit entry with a positive
grant or a review/attempt block reason, including pre-upgrade records. The
limit is lifetime per task; replaying a request adds no entry. After two
recoveries the next stalled or exhausted review
reports `scope_budget_escalation`. Select unresolved findings from the latest
real rejection in `GET /api/v1/tasks/{id}/feedback` and submit them as
`{"findings":[...]}` to `POST /api/v1/tasks/{id}/split` with task-write
permission. For text-only feedback submit `children` drafts instead. The
children start in Backlog. Closing children cannot approve the blocked parent.

In Hub, **Split task** offers the latest review's findings, skipping administrative
reset entries. A newer approval supersedes previous findings. Alternatively enter one
title per line. The limit of 20 includes existing children. Each successful split
advances the parent revision once, including when its status stays blocked. A second
dialog based on the previous revision must reload. Replaying the same idempotency
key and body returns the original result.

The feedback response describes the required input in `unblock_guidance`: `evidence`,
`revised_scope`, or `extra_attempts` when only a new grant needs revised instructions.
Hub separates audit text from instructions for the next run and supplies the
`Guidance:` prefix when appropriate. The server repeats its check under lock. A
blocked goal awaiting independent acceptance still requires its verifier.

Hub keeps the selected run and its revision when the operator opens a review
dialog. A changed task, run or decision disables submission and keeps the text
available to copy. After a conflict, close the dialog to reload the evidence.
The server checks `If-Match` against the locked run. Review, stop, split, retry
guidance and unblock recheck the original credential and project role after
the last write. A missing Design preview leaves a visible hold; a preview that
expires during the write rolls back the unblock and any new reservation.

For an indispensable fact only a human can supply, reject with a blocker
whose message starts with `[requires_human_evidence]`. This category uses
the existing strict reviewer JSON contract. Ordinary references to evidence,
digests and commits are actionable. The English fallback matches only sentences
starting with “deployment-owner evidence is required”, “deployment-owner evidence
required”, “requires deployment-owner evidence”, “only the deployment owner can
provide” or “owner-supplied evidence is required” (case insensitive). It checks
summary, feedback and significant findings on rejection. Use the explicit
category in other languages. A mixed review blocks immediately:
the external prerequisite must be supplied even if code changes remain.
`external_dependency` takes precedence over split, grants and budget checks.
The completed attempt counts; there is no automatic extension or replacement.

For either protected reason, use a reviewer session with CSRF, the current
revision and an explicit `Guidance:` note in the Unblock reason field, e.g.
`{"expected_revision":42,"reason":"Guidance: Owner verified the build; see docs/build.md"}`.
Reference accessible evidence without secrets. The server saves the redacted
guidance for the next run. Include `grant_extra_attempts` only if needed;
the normal grant limits apply. A PAT, ordinary retry or direct queue action
cannot release these blocks. Unblocking starts a new attempt with normal
verification and review.

## Unknown merge outcome

`merge_reconciliation_required` means a worker had permission to merge and
the server lost the result. This can follow project archival, a change to
verification settings, or a task kind that no longer permits merging. The
server keeps the original approval, verify output and task attempt count.
Restoring a project does not establish what happened in Git.
Check the target branch and the approved commit first. If the change is
present or the history is inconclusive, leave the task blocked and reconcile
the run with the owner. Never start a second implementation to check Git.

If a new run is appropriate, open **Unblock** in a reviewer session and
record the branch and observation. The same revision and `Guidance:` rules
apply. This records the human's observation; it does not verify Git remotely.
The recovery itself leaves the review recovery count unchanged. A separate
grant of extra attempts still counts. The server rejects a plain queue
action, a PAT or a stale dialog. A Studio backing task remains ineligible.

An exhausted merge retry budget keeps its `infrastructure_exhausted` reason
and `budget_blocked` outcome. The same branch check applies when the last
issued merge timed out or its lease was lost. Use the run's
`failure.merge_reconciliation_required` in HTTP or MCP, even if the latest
event page only shows a pending retry. The feedback response for the blocked
task requests `unblock_guidance: "evidence"`. An unrelated later builder
outage does not inherit that requirement.

When no worker ever received the merge, `merge_not_allowed` means the task
kind forbids merging. Inspect the saved results. `verify_existing_changed`
requires verifying the intended revision against the current settings.
