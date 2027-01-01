import { QueryClient } from "@tanstack/react-query";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { queryKeys } from "../src/lib/events/reconcile";
import { HubModule } from "../src/modules/hub";
import { HubApiError, type VerifyResultView } from "../src/modules/hub/types";
import {
  createFakeHubApi, makeAutonomyFeature, makePreferences, makeRun, makeRunDetail, makeSession,
  makeTask, PROJECT_ID, SESSION_ID, TASK_ID,
} from "./p6_03_fakes";

async function open(locale: "cs" | "en", surface: "task" | "runs", verify?: VerifyResultView) {
  const user = userEvent.setup({ delay: null });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const run = makeRun({ status: "failed", failure_class: "configuration", failure_reason: "configuration_failed" });
  const runDetail = makeRunDetail({ run });
  runDetail.evidence.verify = verify;
  runDetail.evidence.failure = { class: "configuration", reason: "configuration_failed", provider_auth_required: true };
  const api = createFakeHubApi({ state: {
    preferences: makePreferences({ locale }), runs: verify ? [run] : [], runDetail,
    task: makeTask({ revision: 12, status: "blocked", needs_attention_reason: "provider_auth_required" }),
  } });
  render(<HubModule api={api} queryClient={client} initialProjectId={PROJECT_ID}
    {...(surface === "task" ? { initialTaskId: TASK_ID } : {})}
    preferencesCache={{ load: () => null, save: () => {}, clear: () => {} }} />);
  if (surface === "runs") {
    await screen.findByRole("button", { name: /Add receipt PDF export/ });
    await user.click(screen.getByRole("tab", { name: /Runs|Běhy/ }));
    await user.click(await screen.findByRole("button", { name: /Attempt 2|Pokus 2/ }));
  }
  if (verify) await screen.findByText("Implemented deterministic receipt export.");
  return { api, client, user };
}

const command = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ed2";
it.each([
  ["cs", "blocked", undefined, "Úkol je blokovaný: Vyčerpaný rozpočet"],
  ["en", "ready", undefined, "Ready. The unblock response included no command ID"],
  ["en", "ready", command, `Ready. Command ID returned by unblock: ${command}`],
  ["en", "running", command, "Task status: Running"],
  ["en", "blocked", command, "Task is blocked: Budget exhausted"],
] as const)("shows %s unblock result %s (command %s) only for the returned state", async (locale, status, id, expected) => {
  const { api, client, user } = await open(locale, "task");
  const unblock = api.unblockTask;
  api.unblockTask = async (...args) => {
    const response = await unblock(...args);
    api.state.task = { ...response.task, status, revision: status === "ready" ? 13 : 14,
      needs_attention_reason: status === "blocked" ? "budget_exhausted" : undefined };
    return { ...response, task: { ...api.state.task }, next_command_id: id };
  };
  const name = /Unblock task|Odblokovat úkol/;
  const trigger = await screen.findByRole("button", { name });
  const live = document.querySelector('[data-task-live][role="status"]');
  expect(live).toBeEmptyDOMElement();
  expect(document.querySelector("[data-task-notice]")).toBeNull();
  await user.click(trigger);
  await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name }));
  await waitFor(() => {
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(live?.querySelector("[data-task-notice]")).toHaveTextContent(expected);
  });
  const write = api.calls.findIndex(c => c.method === "unblockTask");
  expect(api.calls[write]?.args).toEqual([TASK_ID, {
    expected_revision: 12, grant_extra_attempts: 0, reset_signature_streak: false,
  }]);
  await waitFor(() => expect(api.calls.slice(write + 1).map(c => c.method)).toEqual(
    expect.arrayContaining(["getTask", "getTaskFeedback"])));
  await waitFor(() => expect(document.querySelector("[data-task-status]")).toHaveAttribute("data-task-status", status));
  expect(client.getQueryData(queryKeys.task(TASK_ID))).toEqual(api.state.task);
  const notice = document.querySelector<HTMLElement>("[data-task-notice]");
  expect(document.querySelector("[data-task-live]")).toBe(live);
  expect(live).toContainElement(notice);
  expect(notice).not.toHaveTextContent(/Task unblocked|Úkol odblokován|reserved|resumed/i);
  if (status !== "ready") expect(notice).not.toHaveTextContent(command);
  expect(api.calls.some(c => ["queueTask", "resumeProjectQueue"].includes(c.method))).toBe(false);
  api.state.task = { ...api.state.task, revision: 15, status: "done", needs_attention_reason: undefined };
  await act(async () => { await client.invalidateQueries({ queryKey: queryKeys.task(TASK_ID) }); });
  await waitFor(() => expect(document.querySelector("[data-task-status]")).toHaveAttribute("data-task-status", "done"));
  expect(document.querySelector("[data-task-notice]")).toBeNull();
  expect(live).toBeEmptyDOMElement();
});

it("refreshes the task on unblock conflict while keeping the original request disabled", async () => {
  const { api, user } = await open("en", "task");
  let writes = 0;
  api.unblockTask = async () => {
    writes++;
    api.state.task = { ...api.state.task, revision: 13, status: "ready", needs_attention_reason: undefined };
    throw new HubApiError(409, { code: "conflict" });
  };
  const name = "Unblock task";
  await user.click(await screen.findByRole("button", { name }));
  const dialog = within(await screen.findByRole("dialog"));
  const submit = dialog.getByRole("button", { name });
  await user.click(submit);
  await waitFor(() => expect(document.querySelector("[data-task-status]")).toHaveAttribute("data-task-status", "ready"));
  expect(submit).toBeDisabled();
  expect(await dialog.findByRole("alert")).toBeVisible();
  expect(writes).toBe(1);
  expect(document.querySelector("[data-task-notice]")).toBeNull();
});

for (const surface of ["task", "runs"] as const) {
  it.each(["en", "cs"] as const)(`${surface}: distinguishes missing, partial and actual usage and escalation costs (%s)`, async locale => {
    const { api, client } = await open(locale, surface, {});
    const { run, evidence } = api.state.runDetail;
    run.escalation = { reason: "retry", hypothesis: "Check export", model: "test", estimated_cost_micros: 250000 };
    const labels = locale === "en" ? ["Input tokens", "Output tokens", "Cost"] : ["Vstupní tokeny", "Výstupní tokeny", "Náklady"];
    const partial = locale === "en" ? "Partial subtotal" : "Částečný mezisoučet";
    const actual = locale === "en" ? "Actual cost" : "Skutečné náklady";
    const zero = locale === "en" ? "0.00" : "0,00";
    const estimate = locale === "en" ? "0.25" : "0,25";
    const check = async (values: string[], actualCost?: string) => {
      await act(async () => { await client.invalidateQueries({ queryKey: queryKeys.runEvidence(run.id) }); });
      await waitFor(() => {
        labels.forEach((label, index) => {
          const value = screen.getByText(label, { selector: "dt" }).nextElementSibling;
          expect(value).toBeVisible();
          expect(value?.textContent).toBe(values[index]);
        });
        const notice = document.querySelector<HTMLElement>("[data-run-escalation]")!;
        expect(within(notice).getByText(estimate, { selector: "[data-run-escalation-cost]" })).toBeVisible();
        if (actualCost !== undefined) {
          expect(within(notice).getByText(actual).nextElementSibling).toBeVisible();
          expect(within(notice).getByText(actual).nextElementSibling?.textContent).toBe(actualCost);
        } else {
          expect(within(notice).queryByText(actual)).toBeNull();
          expect(notice.querySelector("[data-run-escalation-actual-cost]")).toBeNull();
        }
      });
    };
    const known = { input_tokens: "known", output_tokens: "known", cost_micros: "known" } as const;
    const zeros = { input_tokens: 0, output_tokens: 0, cost_micros: 0 };
    run.usage = evidence.usage = undefined;
    await check(["—", "—", "—"]);
    run.usage = { input_tokens: 8, output_tokens: 0, cost_micros: 250000 };
    run.usage_status = { input_tokens: "unknown", output_tokens: "partial", cost_micros: "partial" };
    evidence.usage_status = known;
    await check(["—", `0 (${partial})`, `${estimate} (${partial})`]);
    evidence.usage = { input_tokens: 12, cost_micros: 100000 };
    evidence.usage_status = { input_tokens: "partial", output_tokens: "known", cost_micros: "unknown" };
    await check([`12 (${partial})`, "—", "—"]);
    evidence.usage = zeros;
    evidence.usage_status = { ...known, cost_micros: "partial" };
    await check(["0", "0", `${zero} (${partial})`]);
    evidence.usage_status = known;
    await check(["0", "0", zero], zero);
    evidence.usage_status = undefined;
    evidence.usage = { input_tokens: 0, output_tokens: 16, cost_micros: 250000 };
    await check(["0", "16", estimate], estimate);
  });

  it.each([
    [{ passed: false, command: "verify.sh" }, "unknown", "Verify result unknown"],
    [{ passed: true }, "passed", "Verify passed"],
    [{ passed: true, timed_out: true }, "failed", "Verify failed"],
    [{ passed: true, exit_code: 1 }, "failed", "Verify failed"],
  ] as const)(`${surface}: interprets verify %j as %s`, async (verify, outcome, label) => {
    await open("en", surface, verify);
    const result = document.querySelector("[data-verify-result]");
    expect(result).toHaveAttribute("data-verify-result", outcome);
    expect(result).toHaveTextContent(label);
  });

  it.each(["en", "cs"] as const)(`${surface}: reports timeout and truncated output separately from sign-in recovery (%s)`, async locale => {
    const output = "line one\n" + "x".repeat(500);
    await open(locale, surface, { passed: true, exit_code: 0, timed_out: true, duration_ms: 12345, output_truncated: true, output });
    const result = document.querySelector("[data-verify-result]");
    expect(result).toHaveAttribute("data-verify-result", "failed");
    expect(result).toHaveTextContent(locale === "en" ? "Verify failed" : "Ověření selhalo");
    expect(result).toHaveTextContent(locale === "en" ? "Timed out: Yes" : "Časový limit překročen: Ano");
    expect(result).toHaveTextContent("12345 ms");
    expect(result).toHaveTextContent(locale === "en" ? "Output truncated: Yes" : "Výstup zkrácen: Ano");
    const log = result?.querySelector("pre");
    expect(log?.textContent).toBe(output);
    expect(log).toHaveClass("whitespace-pre-wrap", "[overflow-wrap:anywhere]");
    const guidance = locale === "en"
      ? /Check.*connection.*Notifications.*Reconnect OpenAI.*Unblock task.*Ready.*budget.*selected scope.*authorized.*resume/i
      : /Ověřte.*připojení.*Oznámení.*Znovu připojit OpenAI.*Odblokovat úkol.*Připraveno.*rozpočet.*vybraný rozsah.*souhlas.*obnov/i;
    expect(document.querySelector("[data-run-failure-next-step]")).toHaveTextContent(guidance);
    if (surface === "task") expect(document.querySelector("[data-task-attention-next-step]")).toHaveTextContent(guidance);
  });

  it(`${surface}: distinguishes absent evidence from blank output and zero duration`, async () => {
    const { api, client } = await open("en", surface, {});
    const result = () => document.querySelector("[data-verify-result]");
    expect(result()).toHaveTextContent("Verify result unknown");
    expect(result()).toHaveTextContent("Output unavailable");
    expect(result()).toHaveTextContent("Timed out: Unknown");
    expect(result()).toHaveTextContent("Output truncated: Unknown");
    expect(result()).not.toHaveTextContent(/\d+ ms/);
    api.state.runDetail.evidence.verify = { passed: true, timed_out: false, output_truncated: false, duration_ms: 0, output: "  " };
    await act(async () => { await client.invalidateQueries({ queryKey: queryKeys.runEvidence(api.state.runDetail.run.id) }); });
    await waitFor(() => expect(result()).toHaveTextContent("Output is blank"));
    expect(result()).toHaveTextContent("Verify passed");
    expect(result()).toHaveTextContent("Timed out: No");
    expect(result()).toHaveTextContent("Output truncated: No");
    expect(result()).toHaveTextContent("0 ms");
  });
}

it.each(["en", "cs"] as const)("shows each autonomy feature's own verification and keeps the decision controls separate (%s)", async locale => {
  const user = userEvent.setup({ delay: null });
  const features = [
    makeAutonomyFeature({ verify_output: "stdout from latest run", verify_duration_ms: 0, verify_timed_out: false }),
    makeAutonomyFeature({ task_id: "timeout", status: "failed", run_status: "failed", can_decide: false,
      verify_timed_out: true, verify_output: "", verify_output_truncated: true, verify_duration_ms: 900023 }),
    makeAutonomyFeature({ task_id: "legacy", verify_exit_code: undefined }),
    makeAutonomyFeature({ task_id: "pending", run_id: undefined, verify_command: undefined, verify_exit_code: undefined }),
  ];
  const api = createFakeHubApi({ state: {
    session: makeSession({ available_projects: [
      { id: PROJECT_ID, name: "Checkout Revamp", slug: "checkout-revamp", status: "active", role: "manager" },
    ] }),
    preferences: makePreferences({ locale }), autonomyFeatures: features,
  } });
  render(<HubModule api={api} initialProjectId={PROJECT_ID}
    preferencesCache={{ load: () => null, save: () => {}, clear: () => {} }} />);
  await screen.findByText("Add receipt PDF export");
  await user.click(screen.getByRole("tab", { name: /Autonomy|Autonomie/ }));
  const button = `[data-autonomy-session-open="${SESSION_ID}"]`;
  await waitFor(() => expect(document.querySelector(button)).toBeVisible());
  await user.click(document.querySelector(button)!);
  const dialog = await screen.findByRole("dialog", { name: /Session detail|Detail relace/ });
  const card = (id: string) => dialog.querySelector(`[data-autonomy-feature="${id}"]`)!;
  await waitFor(() => expect(card(TASK_ID)).toBeVisible());
  const result = (id: string) => card(id).querySelector("[data-verify-result]");
  expect(result("timeout")).toHaveAttribute("data-verify-result", "failed");
  expect(result("timeout")).toHaveTextContent("900023 ms");
  expect(result("timeout")).toHaveTextContent(locale === "en" ? "Output truncated: Yes" : "Výstup zkrácen: Ano");
  expect(result("timeout")).toHaveTextContent(locale === "en" ? "Output is blank" : "Výstup je prázdný");
  expect(result("legacy")).toHaveAttribute("data-verify-result", "unknown");
  expect(result("legacy")).toHaveTextContent(locale === "en" ? "Timed out: Unknown" : "Časový limit překročen: Neznámo");
  expect(result("pending")).toBeNull();
  expect(result(TASK_ID)).toHaveAttribute("data-verify-result", "passed");
  expect(result(TASK_ID)).toHaveTextContent("0 ms");
  const log = result(TASK_ID)!.querySelector("pre");
  expect(log).not.toBeVisible();
  await user.click(result(TASK_ID)!.querySelector("summary")!);
  expect(log).toBeVisible();
  expect(log?.textContent).toBe("stdout from latest run");
  expect(card(TASK_ID).querySelector("[data-autonomy-feature-approve]")).toBeEnabled();
  expect(card("timeout").querySelector("[data-autonomy-feature-approve]")).toBeNull();
  expect(api.state.autonomyFeatures).toEqual(features);
  expect(api.calls.some(c => c.method === "decideAutonomyFeature")).toBe(false);
});

it("does not announce a late Ready reply over a newer budget block", async () => {
  const { api, client, user } = await open("en", "task");
  const unblock = api.unblockTask;
  let release!: () => void;
  const pending = new Promise<void>(resolve => { release = resolve; });
  api.unblockTask = async (...args) => {
    const response = await unblock(...args);
    await pending;
    return { ...response, next_command_id: command };
  };
  const name = "Unblock task";
  await user.click(await screen.findByRole("button", { name }));
  await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name }));
  api.state.task = { ...api.state.task, revision: 14, status: "blocked", needs_attention_reason: "budget_exhausted" };
  await act(async () => { await client.invalidateQueries({ queryKey: queryKeys.task(TASK_ID) }); });
  await act(async () => { release(); });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(document.querySelector("[data-task-attention-reason]")).toHaveTextContent("Budget exhausted");
  expect(document.querySelector("[data-task-notice]")).toBeNull();
  expect(client.getQueryData(queryKeys.task(TASK_ID))).toEqual(api.state.task);
});
