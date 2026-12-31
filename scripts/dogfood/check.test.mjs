import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const cli = fileURLToPath(new URL('./check.mjs', import.meta.url));
function invoke(input, ...args) {
  const result = spawnSync(process.execPath, [cli, ...args], { input, encoding: 'utf8' });
  assert.ifError(result.error);
  return result;
}

// Synthetic records exist only in the test process and the checker's stdin.
function fixture() {
  let serial = 0;
  const id = () => `00000000-0000-7000-8000-${String(++serial).padStart(12, '0')}`;
  const hash = () => String(++serial).padStart(64, '0');
  const refs = names => Object.fromEntries(names.split(' ').map(key => [key, hash()]));
  const project_id = id();
  const worker_id = id();
  const tasks = Array.from({ length: 10 }, (_, i) => {
    const task_id = id();
    const common = { project_id, task_id, worker_id };
    const runs = [];
    if (i < 2) {
      for (const finished_ms of [2, 3]) runs.push({ ...common, id: id(), status: 'failed',
        failure_class: 'review_rejection', finished_ms,
        rejection: { feedback_signature: hash(), returned_ready: true } });
    }
    if (i === 3) runs.push({ ...common, id: id(), status: 'failed', finished_ms: 4,
      failure_class: 'infrastructure' });
    const run_id = id();
    const human = i === 0;
    runs.push({ ...common, id: run_id, status: 'succeeded', finished_ms: 5, base_branch: 'dev',
      merge_commit: hash().slice(-40), verify: { passed: true, exit_code: 0, timed_out: false },
      review: { awaiting_human: false, reviewer_verdict: 'approve', latest_decision: {
        id: id(), task_id, run_id, source: human ? 'human' : 'reviewer_agent',
        actor_account_id: human ? id() : null, verdict: 'approve' } } });
    return { id: task_id, project_id, status: 'done', kind: human ? 'visual_task' : 'implementation',
      role_key: human ? 'designer' : 'programmer', attempts_used: i < 2 ? 2 : 0, max_attempts: 4,
      queue_ms: 1, merge_policy: human ? 'human_approval' : 'full_autonomy', runs,
      acceptance_sha256: hash(), budget: { decision: 'allow', task_spent_micros: 10,
        limit_micros: 12, task_spent_tokens: 30, limit_tokens: null, unknown_cost_entries: 0,
        unknown_token_entries: 0 },
      ...(human && { proof: { kind: 'proof', run_id, project_id, task_id, round_id: id(),
        artifact_id: id(), actor_account_id: id(), available: true, acknowledgement_only: true } }) };
  });
  return { version: 1, start_ms: 1, end_ms: 6, project_id, dev_commit: hash().slice(-40),
    open_blockers: 0, task_count: tasks.length, tasks, owner: refs('criteria switch'),
    retirement: refs('legacy_import_verified archive_scan no_runtime_dependency owner_archive'),
    checks: refs('scope_and_inventory profile_and_toolchains supervisor_opencode worktree_canary secret_permissions redaction lockfiles dependency_audits security dev_ci retry_events repeated_failure_gate infra_accounting budget_enforcement knowledge_lifecycle audit design_human_only brief ops_and_board backup_verified restore_drill pause_drain_resume fallback_drill legacy_read_only parity_review blocker_register') };
}

function check(data, code, ...labels) {
  const result = invoke(JSON.stringify(data, null, 2));
  assert.equal(result.status, code, result.stdout + result.stderr);
  assert.equal(result.stderr, '');
  const report = JSON.parse(result.stdout);
  for (const label of labels) assert.ok(report.unresolved.includes(label), label);
  assert.equal(report.cutover_authorized, false);
  assert.equal(report.human_verification_required, true);
  return report;
}

test('distinct task outcomes and rejection progress are deterministic', () => {
  const report = check(fixture(), 0);
  assert.deepEqual(report, check(fixture(), 0));
  assert.deepEqual(report.unresolved, []);
  assert.deepEqual(report.metrics, { tasks: 10, done: 10, blocked: 0, runs: 15, failed: 5,
    infrastructure: 1, task_attributable: 0, review_rejection: 4, configuration: 0, retries: 5,
    merged: 10, progressing: 2, visual: 1, human: 1, by_role: { designer: 1, programmer: 9 } });
});

test('missing evidence, owner decisions and fallback retirement remain distinct', () => {
  check({}, 1, 'tasks', 'checks.dev_ci', 'checks.restore_drill', 'checks.fallback_drill', 'owner.switch');
  const data = fixture();
  delete data.retirement;
  assert.equal(check(data, 1, 'retirement.legacy_import_verified').switch_checklist_complete, true);
  delete data.owner.switch;
  const report = check(data, 1, 'owner.switch');
  assert.equal(report.automatic, true);
  assert.equal(report.switch_checklist_complete, false);
  data.open_blockers = 1;
  data.checks.dev_ci = false;
  assert.equal(check(data, 1, 'checks.dev_ci', 'open_blockers').automatic, false);
});

test('even an extra blocked task prevents passing', () => {
  const data = fixture();
  data.task_count++;
  check(data, 1, 'task_count');
  data.tasks.push({ status: 'blocked' });
  const report = check(data, 1, 'tasks[10].blocked');
  assert.equal(report.metrics.merged, 10);
  assert.equal(report.metrics.blocked, 1);
});

test('duplicate identities, wrong project, wrong branch and stale runs fail', () => {
  const data = fixture();
  const [a, b, c, d] = data.tasks;
  b.id = a.id;
  c.runs[0].project_id = b.runs[0].id;
  d.runs[1].base_branch = 'main';
  d.runs[1].finished_ms = 3;
  d.runs[1].merge_commit = c.runs[0].merge_commit;
  d.runs[1].id = c.runs[0].id;
  check(data, 1, 'tasks[1].id', 'tasks[2].runs[0].scope', 'tasks[3].runs[1].base_branch',
    'tasks[3].runs[1].finished_ms', 'tasks[3].runs[1].merge_commit', 'tasks[3].runs[1].id');
});

test('repeating feedback is not progression', () => {
  const data = fixture();
  const runs = data.tasks[0].runs;
  runs[1].rejection.feedback_signature = runs[0].rejection.feedback_signature;
  assert.equal(check(data, 1, 'progressing_tasks_min_2').metrics.progressing, 1);
});

test('proof cannot replace verification, review or a human decision', () => {
  const data = fixture();
  const a = data.tasks[0];
  const run = a.runs.at(-1);
  a.proof.run_id = a.runs[0].id;
  run.verify.timed_out = true;
  run.review.reviewer_verdict = 'reject';
  run.review.latest_decision.actor_account_id = null;
  check(data, 1, 'tasks[0].proof.run', 'tasks[0].proof.separate_human_review',
    'tasks[0].runs[2].verify_result', 'tasks[0].runs[2].reviewer', 'tasks[0].runs[2].decision.source');
});

test('unknown, unbounded and over-budget spend; invalid roles and attempts', () => {
  const data = fixture();
  data.tasks[0].budget.unknown_cost_entries = 1;
  data.tasks[1].budget.limit_micros = null;
  data.tasks[2].budget.limit_micros = 9;
  data.tasks[3].budget.decision = 'wait';
  data.tasks[4].attempts_used = 8;
  data.tasks[5].role_key = 'private_marker';
  const report = check(data, 1, 'tasks[0].budget.unknown', 'tasks[1].budget.limit',
    'tasks[2].budget.micros', 'tasks[3].budget.decision', 'tasks[4].attempts', 'tasks[5].role_key');
  assert.ok(!JSON.stringify(report).includes('private_marker'));
});

test('bounded input, strict fields, no echo of private values, paths or parse errors', () => {
  for (const text of ['', '{"version":0,"version":1}', ' '.repeat(524289), '['.repeat(13),
    '{"secret":"/private/fake_marker"}', '{"x":1e3}', '{"x":"\\u0061"}']) {
    const result = invoke(text);
    assert.equal(result.status, 2);
    assert.equal(result.stdout, '');
    assert.match(result.stderr, /^Invalid input: provide one bounded checklist JSON on stdin \(version 1\).\n$/);
  }
  const extra = invoke('{}', '/private/fake_marker');
  assert.equal(extra.status, 2);
  assert.ok(!extra.stderr.includes('fake_marker'));
  const data = fixture();
  data.tasks[0].runs[0].fake_marker = 'fake_secret';
  const report = check(data, 1, 'tasks[0].runs[0].unexpected_field');
  assert.doesNotMatch(JSON.stringify(report), /fake_marker|fake_secret/);
});
