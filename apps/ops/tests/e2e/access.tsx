import { createRoot } from "react-dom/client";
import { OpsApp } from "../../src/app/OpsApp";
import { opsActionRenderer } from "../../src/features/actions";
import "../../src/styles.css";
import {
  createFakeApi, emptyPreferences, fixtureAuditEvents, fixtureStaleSnapshot,
  fixtureWorkerDetail, fixtureWorkers, fixtureUpdateJobView,
} from "../fakes";

const workers = location.hash.startsWith("#workers-");
const locale = location.hash.endsWith("-cs") ? "cs" : "en";
const outsideHistory = location.hash.startsWith("#workers-detail-");
const list = fixtureWorkers();
const snapshot = fixtureStaleSnapshot();
const stale = snapshot.workers[1]!;
const draining = list.workers[1]!;
Object.assign(draining, {
  name: `build-${"longname".repeat(12)}-02`,
  status: "draining",
  wire_status: "online",
  active_leases: 1,
  used_slots: 1,
  version: stale.reported_version,
  build_commit: stale.reported_build_commit,
  last_heartbeat_at: list.workers[0]!.last_heartbeat_at,
  last_heartbeat_age_ms: list.workers[0]!.last_heartbeat_age_ms,
});
stale.name = draining.name;
Object.assign(list.workers[0]!, { status: "offline", wire_status: "offline" });
Object.assign(list.summary, { online: 1, offline: 1, draining: 1, active_leases: 1, used_slots: 1 });
let job = fixtureUpdateJobView({ status: "installed", installed_version: "0.2.0" });

const event = fixtureAuditEvents()[0]!;
const api = createFakeApi({
  getPreferences: async () => ({ preferences: { ...emptyPreferences(), locale } }),
  getWorkers: async () => list,
  listUpdateJobs: async () => ({ items: outsideHistory ? [] : [job] }),
  getUpdateJob: async () => job,
  abandonUpdate: async () => {
    job = { ...job, status: "failed", last_error_code: "operator_abandoned" };
    return job;
  },
  getStaleBuilds: async () => snapshot,
  getWorkerDetail: async (id) => ({
    ...fixtureWorkerDetail(),
    ...list.workers.find(worker => worker.worker_id === id)!,
    ...(id === job.worker_id && job.status === "installed"
      ? { active_update_job_id: job.job_id, update_recovery_available: true }
      : {}),
    build_status: snapshot.workers.find(worker => worker.worker_id === id)!,
    expected_commit: snapshot.expected_commit!,
    desired_state: id === draining.worker_id ? "update" : "run",
  }),
  listAuditEvents: async () => ({
    items: Array.from({ length: 48 }, (_, index) => ({
      ...event,
      id: `audit-${index}`,
      seq: 48 - index,
      action: `fixture.event.${index}`,
    })),
    has_more: false,
  }),
});
if (workers) Object.assign(window, { workerCalls: api.calls });

createRoot(document.getElementById("root")!).render(
  <OpsApp api={api} initialView={workers ? "workers" : "access"} renderAction={opsActionRenderer} />,
);
