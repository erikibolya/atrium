# AT-S13 — Subscription quota for planning and independent review

## AT-S13.1 — Source check (2026-12-24)

Checked official documentation and published schemas. No live accounts or models were used.

| Surface | Evidence and support in Atrium |
| --- | --- |
| OpenCode V2, explicit `opencode-go/<model>` | [Provider selector and Go plan](https://opencode.ai/docs/console/go/), [V2 API, Usage](https://opencode.ai/docs/build/api/) and [published OpenAPI](https://opencode.ai/docs/openapi.json), `UsageLimits.Info`, `Go`, `Meter`. **Automatic** via experimental `GET /api/experimental/usage/limits` on the existing runtime with `location[directory]` set to the session worktree. `data` can be null; `go` can be absent. Read `rolling` (5 hours), `weekly`, `monthly` independently, `percent` in 0–100 and `resetsAt` in Unix **milliseconds**. `limited` is a boolean. Ignore Console budgets, workspace and location metadata. Experimental support can change by build. The separate Go key API uses ISO timestamps; Atrium does not call it. |
| OpenCode V2, ChatGPT / Codex sign-in | [OpenCode providers](https://opencode.ai/docs/providers/) describes plan usage with no displayed cost. V2 Usage exposes Go meters and Console budgets, with **no documented ChatGPT meter**. Use **manual** observations from [Settings → Usage](https://help.openai.com/en/articles/11369540-using-codex-with-your-chatgpt-plan). The documented shared allowance has five-hour and weekly windows for Plus/Business Standard and weekly only for Pro/Business Premium. Record only the windows actually shown. |
| Codex app-server (distinct runtime) | [Official ChatGPT rate limits](https://learn.chatgpt.com/docs/app-server) documents `account/rateLimits/read`, `usedPercent`, `windowDurationMins` and `resetsAt` in Unix **seconds**. This does not establish that a separately signed-in Codex runtime represents the account of the OpenCode run. No app-server login, credential transfer, CLI scraping or private endpoint. |
| API keys, session stats and context | [OpenAI rate limits](https://platform.openai.com/docs/guides/rate-limits) and [OpenCode V2 API](https://opencode.ai/docs/build/api/) expose request/token limits, costs or context usage. **Unsupported** as subscription observations. No conversion from AT-S02. |
| Legacy `0.15`, other major versions, implicit default, Claude, Gemini, Copilot and custom providers | **Unknown** percentage support through these combinations. The [V2 provider page](https://opencode.ai/docs/providers/) does not establish a common plan meter. Manual fallback only where the operator knows the exact shared subscription and sees a direct percentage. |

### Measurement contract

- Keep each valid Go meter from a partial response, including a reported zero.
  If none of the three known windows is valid, record the boundary as unavailable.
  A missing window contributes no delta. Other windows can still have a complete
  pair. A previous real snapshot remains subject to its own reset time.
- V2 `UsageLimits.Meter.percent` declares a number in 0–100 without `multipleOf` or precision metadata. Atrium rounds automatic readings to the nearest 1 bp (0.01 percentage point), its fixed storage resolution. This says nothing about provider accuracy. Both 12.0 and 12.5 use this step and yield a 50 bp increase.
- Each valid reading with a reset contributes an interval `[observed_ms, reset_ms)`. Merge overlapping intervals in observation order before evaluating phase deltas. A flat meter, an isolated reading or overlapping phases can extend a cycle without contributing consumption. Invalid and future readings cannot extend the cycle or alter observation spans. A reading exactly at the latest reset starts a new cycle. A late forecast may conservatively exclude a real increase near rollover.
- Regression: 17:50 10→12% (reset 18:00), 17:55 12→12% (18:01), 18:00:10 10→12% (18:01) yield one usable sample and 2 pp total. The flat reading extends the cycle through 18:00:10.
- Non-identifying pool key = project UUID + `shared` (one manually tracked subscription, intended for ChatGPT/Codex) or `go` (one Go subscription). All workers in that project must use the same account per pool. Do not mix separate accounts, unrelated providers or distinct Codex buckets in a pool. No account identifiers are collected. Other projects and applications remain unobserved external activity. Project isolation takes precedence over correlating across projects.
- The server binds project, task, run, role and dispatched model selector (null for runtime default). Each eligible run records one subscription measurement. Aria runs measure the planning session, even when a separate reviewer checks the plan. Other eligible runs measure the reviewer. Token and cost accounting covers both sessions independently. A task may have several runs.
- Repeated `(run, before|after)` deliveries and `(run, side, window)` manual observations are immutable; identical replays succeed. Latest observation wins per window; conflicting simultaneous snapshots or an expired reset yield unknown current usage. Never sum account states. Ignore stale deltas revisiting a percentage range already counted against the same reset, even if worker clocks disagree.
- Use Unix milliseconds and integer hundredths of a percentage point (bp). Manual precision is the number of displayed decimal places (step 100, 10 or 1 bp). If only remaining is displayed, enter 100 minus remaining. Record the actual observation time, even when submitting later. Missing reset permits a snapshot only. No pair across different resets, a decline, an interrupted or absent edge, or observations inside the phase or more than five minutes outside it. A change below the coarser display step is unknown; otherwise truncate down to that step.
- Exclude both sides of any overlap across roles/workers in the same pool, including observation spans. A dropped edge expands the uncertain interval to the run boundary. Role totals sum usable deltas across recorded history, so they may exceed 100 pp. Aggregate usable phases by task; exclude tasks with any unusable phase in that window. Typical = median of at least three complete task totals (even count: midpoint in whole bp). Show usable count even below threshold. Estimates may include activity outside Atrium, and rounded meters can hide work.

## AT-S13.2 — Persistence and HTTP

For a team-restricted PAT, filter by the task's current team before computing snapshots, overlaps, role totals or task counts. Manual writes check the same allowlist while holding a shared lock on the task. Hidden and unassigned tasks return 404 for these writes.

Migration `0081_subscription_quota.sql` stores the dispatched reviewer model and sanitized, typed evidence separately from manual readings. The run FK cascades on deletion. The API accepts no provider response, credential, account label, free-text reason or client-supplied task/project/model.

- `GET /api/v1/projects/{project_id}/quota` requires project read. Returns `windows` and `phases` including collection status and saved readings. All recorded phases are returned; large histories may need pagination later.
- `POST` to that project path requires budget-management permission, project write scope and normal session CSRF. Body: `run_id`, `edge` (`before` or `after`), `reading` (`window`, `observed_ms`, `reset_ms`, `used_bp`, `step_bp`). Only supplement a recorded unavailable boundary. A different value on replay returns conflict.
- `POST /api/v1/worker/commands/{command_id}/quota` requires worker event scope, bound non-revoked worker, project allowlist and matching active lease/run. Only the typed boundary is persisted; lease material is used for validation only. The command lock serializes replays. No queue transitions or cost entries.

## AT-S13.3 — Execution

After runtime start and session creation, collect immediately before prompt and after completion, before stopping the runtime. Only explicit V2 Go uses a meter call (750 ms deadline); otherwise record a reason. Submission has its own 500 ms deadline. Cancellation or prompt failure marks the end interrupted when still deliverable. A network outage or process kill can leave one or both edges missing; no reconstruction and no changes to attempts, verification or verdict.

## AT-S13.4 — Desktop

At the next reset the open tab marks current usage and remaining quota unknown. Historical totals and estimates remain visible. Refresh to fetch new observations.

Project settings → Subscription / Předplatné, next to budgets. Select the run and review the boundary times, choose side and window, enter the observed percentage, UTC time and optional next reset, save and reload. Enter before and after separately. Viewers can inspect history without write controls. The view resets on project change. Tests: [inventory](../TESTING.md).
