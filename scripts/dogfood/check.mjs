// Offline review aid for the projection in docs/runbooks/dogfooding.md.
// Only fixed diagnostics and array positions may reach stdout.

const uuid = value => typeof value === 'string' &&
  /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(value);
const digest = value => typeof value === 'string' && /^(?!0+$)[0-9a-f]{64}$/.test(value);
const commit = value => typeof value === 'string' && /^(?!0+$)[0-9a-f]{40}$/.test(value);
const count = value => Number.isSafeInteger(value) && value >= 0;
const object = value => value !== null && typeof value === 'object' && !Array.isArray(value);
const roles = ['orchestrator', 'designer', 'programmer', 'reviewer', 'qa'];
const checks = [
  'scope_and_inventory', 'profile_and_toolchains', 'supervisor_opencode', 'worktree_canary',
  'secret_permissions', 'redaction', 'lockfiles', 'dependency_audits', 'security', 'dev_ci',
  'retry_events', 'repeated_failure_gate', 'infra_accounting', 'budget_enforcement',
  'knowledge_lifecycle', 'audit', 'design_human_only', 'brief', 'ops_and_board',
  'backup_verified', 'restore_drill', 'pause_drain_resume', 'fallback_drill',
  'legacy_read_only', 'parity_review', 'blocker_register',
];

function assess(input) {
  const issues = [];
  function require(ok, label) {
    if (!ok) issues.push(label);
  }
  // Return an empty record for missing sections so each absent check is visible.
  function record(value, label, keys) {
    if (!object(value)) {
      require(false, label);
      return {};
    }
    require(Object.keys(value).every(key => keys.includes(key)), `${label}.unexpected_field`);
    return value;
  }
  function rows(value, label, max) {
    if (Array.isArray(value) && value.length > 0 && value.length <= max) return value;
    require(false, label);
    return [];
  }
  const root = record(input, 'input', ['version', 'project_id', 'start_ms', 'end_ms', 'dev_commit',
    'tasks', 'task_count', 'open_blockers', 'checks', 'owner', 'retirement']);
  require(root.version === 1, 'version');
  require(uuid(root.project_id), 'project_id');
  require(count(root.start_ms) && root.start_ms > 0 && count(root.end_ms) &&
    root.end_ms > root.start_ms, 'window');
  require(commit(root.dev_commit), 'dev_commit');
  require(root.open_blockers === 0, 'open_blockers');
  const evidence = record(root.checks, 'checks', checks);
  for (const key of checks) require(digest(evidence[key]), `checks.${key}`);

  const ids = new Set();
  const merges = new Set();
  function unique(value, label) {
    require(uuid(value) && !ids.has(value), label);
    ids.add(value);
  }
  const metrics = { tasks: 0, done: 0, blocked: 0, runs: 0, failed: 0, infrastructure: 0,
    task_attributable: 0, review_rejection: 0, configuration: 0, retries: 0,
    merged: 0, progressing: 0, visual: 0, human: 0, by_role: {} };
  const tasks = rows(root.tasks, 'tasks', 100);
  require(root.task_count === tasks.length && tasks.length > 0, 'task_count');
  metrics.tasks = tasks.length;
  for (const [i, item] of tasks.entries()) {
    const before = issues.length;
    const p = `tasks[${i}]`;
    const t = record(item, p, ['id', 'project_id', 'kind', 'status', 'role_key', 'merge_policy',
      'attempts_used', 'max_attempts', 'queue_ms', 'budget', 'runs', 'proof', 'acceptance_sha256']);
    unique(t.id, `${p}.id`);
    require(t.project_id === root.project_id && uuid(t.project_id), `${p}.project_id`);
    require(['implementation', 'visual_task'].includes(t.kind), `${p}.kind`);
    if (t.status === 'blocked') metrics.blocked++;
    if (t.status === 'done') metrics.done++;
    require(t.status === 'done', `${p}.${t.status === 'blocked' ? 'blocked' : 'status'}`);
    require(roles.includes(t.role_key), `${p}.role_key`);
    require(['human_approval', 'full_autonomy'].includes(t.merge_policy), `${p}.merge_policy`);
    require(count(t.attempts_used) && count(t.max_attempts) && t.max_attempts > 0 &&
      t.attempts_used <= t.max_attempts, `${p}.attempts`);
    require(count(t.queue_ms), `${p}.queue_ms`);
    require(digest(t.acceptance_sha256), `${p}.acceptance_sha256`);
    const b = record(t.budget, `${p}.budget`, ['decision', 'task_spent_micros', 'limit_micros',
      'task_spent_tokens', 'limit_tokens', 'unknown_cost_entries', 'unknown_token_entries']);
    require(b.decision === 'allow', `${p}.budget.decision`);
    require(b.unknown_cost_entries === 0 && b.unknown_token_entries === 0, `${p}.budget.unknown`);
    for (const unit of ['micros', 'tokens']) {
      const spent = b[`task_spent_${unit}`];
      const limit = b[`limit_${unit}`];
      require(count(spent) && (limit === null || (count(limit) && spent <= limit)),
        `${p}.budget.${unit}`);
    }
    require(count(b.limit_micros) || count(b.limit_tokens), `${p}.budget.limit`);

    const runs = rows(t.runs, `${p}.runs`, 64);
    const signatures = new Set();
    metrics.runs += runs.length;
    metrics.retries += Math.max(0, runs.length - 1);
    let previous = root.start_ms;
    for (const [j, entry] of runs.entries()) {
      const q = `${p}.runs[${j}]`;
      const final = j === runs.length - 1;
      const fields = ['id', 'project_id', 'task_id', 'worker_id', 'status', 'finished_ms'];
      const r = record(entry, q, fields.concat(final
        ? ['base_branch', 'merge_commit', 'verify', 'review']
        : ['failure_class', 'rejection']));
      unique(r.id, `${q}.id`);
      require(uuid(r.worker_id), `${q}.worker_id`);
      require(r.task_id === t.id && r.project_id === root.project_id, `${q}.scope`);
      require(count(r.finished_ms) && r.finished_ms >= previous && r.finished_ms <= root.end_ms,
        `${q}.finished_ms`);
      previous = r.finished_ms;
      if (r.status === 'failed') metrics.failed++;
      if (!final) {
        require(r.status === 'failed', `${q}.status`);
        if (['infrastructure', 'task_attributable', 'review_rejection', 'configuration']
          .includes(r.failure_class)) metrics[r.failure_class]++;
        else require(false, `${q}.failure_class`);
        if (r.failure_class === 'review_rejection') {
          const d = record(r.rejection, `${q}.rejection`, ['feedback_signature', 'returned_ready']);
          require(digest(d.feedback_signature), `${q}.feedback_signature`);
          require(d.returned_ready === true, `${q}.returned_ready`);
          signatures.add(d.feedback_signature);
        } else require(!Object.hasOwn(r, 'rejection'), `${q}.rejection`);
        continue;
      }
      require(r.status === 'succeeded', `${q}.status`);
      require(r.base_branch === 'dev', `${q}.base_branch`);
      require(commit(r.merge_commit) && !merges.has(r.merge_commit), `${q}.merge_commit`);
      merges.add(r.merge_commit);
      const v = record(r.verify, `${q}.verify`, ['passed', 'exit_code', 'timed_out']);
      require(v.passed === true && v.exit_code === 0 && v.timed_out === false, `${q}.verify_result`);
      const review = record(r.review, `${q}.review`, ['awaiting_human', 'reviewer_verdict', 'latest_decision']);
      require(review.awaiting_human === false && review.reviewer_verdict === 'approve', `${q}.reviewer`);
      const d = record(review.latest_decision, `${q}.decision`, ['id', 'task_id', 'run_id', 'source',
        'verdict', 'actor_account_id']);
      unique(d.id, `${q}.decision.id`);
      require(d.task_id === t.id && d.run_id === r.id, `${q}.decision.scope`);
      require(d.verdict === 'approve', `${q}.decision.verdict`);
      const human = d.source === 'human' && uuid(d.actor_account_id);
      require(human || (t.merge_policy === 'full_autonomy' && d.source === 'reviewer_agent' &&
        d.actor_account_id === null), `${q}.decision.source`);
      if (t.kind === 'visual_task') {
        const proof = record(t.proof, `${p}.proof`, ['round_id', 'artifact_id', 'available', 'run_id', 'kind',
          'task_id', 'project_id', 'actor_account_id', 'acknowledgement_only']);
        unique(proof.round_id, `${p}.proof.round_id`);
        unique(proof.artifact_id, `${p}.proof.artifact_id`);
        require(proof.kind === 'proof' && proof.run_id === r.id, `${p}.proof.run`);
        require(proof.available === true && proof.task_id === t.id && proof.project_id === t.project_id &&
          uuid(proof.actor_account_id) && proof.acknowledgement_only === true, `${p}.proof.confirmation`);
        require(human, `${p}.proof.separate_human_review`);
      } else require(!Object.hasOwn(t, 'proof'), `${p}.proof`);
      if (issues.length === before) {
        metrics.merged++;
        metrics.by_role[t.role_key] = (metrics.by_role[t.role_key] ?? 0) + 1;
        if (human) metrics.human++;
        if (signatures.size >= 2) metrics.progressing++;
        if (t.kind === 'visual_task') metrics.visual++;
      }
    }
  }
  require(metrics.merged >= 10, 'merged_min_10');
  require(metrics.progressing >= 2, 'progressing_tasks_min_2');
  require(metrics.visual >= 1, 'visual_tasks_min_1');
  const automatic = issues.length === 0;
  const owner = record(root.owner, 'owner', ['criteria', 'switch']);
  for (const key of ['criteria', 'switch']) require(digest(owner[key]), `owner.${key}`);
  const switchChecklist = issues.length === 0;
  const retirementKeys = ['legacy_import_verified', 'archive_scan', 'no_runtime_dependency', 'owner_archive'];
  const retirement = record(root.retirement, 'retirement', retirementKeys);
  for (const key of retirementKeys) require(digest(retirement[key]), `retirement.${key}`);
  return { automatic, switch_checklist_complete: switchChecklist, metrics, unresolved: issues,
    human_verification_required: true, cutover_authorized: false };
}

async function main() {
  try {
    if (process.argv.length !== 2) throw Error();
    const chunks = [];
    let bytes = 0;
    for await (const chunk of process.stdin) {
      bytes += chunk.length;
      if (bytes > 524288) throw Error();
      chunks.push(chunk);
    }
    const text = Buffer.concat(chunks).toString('utf8');
    // Narrow JSON subset: no escapes or spaces inside strings. Round-trip catches
    // duplicate keys, numeric rounding and noncanonical numbers before assessment.
    if (/[^a-z0-9_"\s:,{}\[\]-]/.test(text)) throw Error();
    let depth = 0;
    for (const c of text) {
      if (c === '{' || c === '[') depth++;
      if (c === '}' || c === ']') depth--;
      if (depth > 12) throw Error();
    }
    const data = JSON.parse(text);
    if (JSON.stringify(data) !== text.replace(/[ \t\r\n]/g, '')) throw Error();
    const report = assess(data);
    console.log(JSON.stringify(report));
    process.exitCode = report.unresolved.length ? 1 : 0;
  } catch {
    console.error('Invalid input: provide one bounded checklist JSON on stdin (version 1).');
    process.exitCode = 2;
  }
}

await main();
