import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { checkedPath } from "../lib/files.mjs";
import { parseJson } from "../lib/json.mjs";

// Only these compile-time constants enter SQL. Never serialize whole source
// rows: accounts and runs in particular may have additional sensitive columns.
const projection = {
  snapshot: "exported_at",
  accounts: "id,email,display_name,global_role",
  roles: "id,name",
  projects: "id,name,slug,description,default_branch,status,owner_account_id,created_at",
  memberships: "id,project_id,account_id,role,can_review",
  tasks: "id,project_id,parent_task_id,title,description,acceptance_criteria,status,kind,priority,role_id,budget_usd,depends_on_task_ids,created_at",
  runs: "id,task_id,status,attempt,summary,verify_stdout,started_at,ended_at,cost_usd,tokens",
  run_events: "id,run_id,type,payload,created_at",
  knowledge_documents: "id,project_id,scope,role_id,title,body,status,created_at",
  design_studies: "id,project_id,task_id,title,brief,status,variants,decisions",
  artifacts: "id,project_id,task_id,run_id,kind,mime,path,size_bytes,sha256",
};

const tables = Object.keys(projection);
const sql = `
BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL search_path = pg_catalog;
SET LOCAL row_security = off;
SET LOCAL TIME ZONE 'UTC';
SET LOCAL DateStyle = 'ISO, YMD';
SELECT current_setting('server_version_num')::integer / 10000 = 17
  AND current_setting('transaction_read_only') = 'on'
  AND current_setting('default_transaction_read_only') = 'on'
  AND (SELECT count(*) FROM pg_catalog.pg_class c
    JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
    WHERE n.nspname = 'agentatrium' AND c.relkind = 'r'
      AND NOT c.relrowsecurity AND NOT c.relhassubclass
      AND c.relname IN (${tables.map(name => `'${name}'`).join(",")})) = ${tables.length}
  AS supported \\gset
\\if :supported
${tables.map(name => `
SELECT pg_catalog.json_build_array('${name}', pg_catalog.row_to_json(r))
FROM (SELECT ${projection[name]} FROM ONLY agentatrium.${name} LIMIT 1001) r;
`).join("")}
\\endif
ROLLBACK;
`;

export function readDatabase() {
  const { LEGACY_PG_SOCKET: host, LEGACY_PG_USER: user, LEGACY_PG_DATABASE: database,
    LEGACY_PG_PORT: port = "5432", LEGACY_PSQL: binary } = process.env;
  if (!binary || !path.isAbsolute(binary) || !host || !/^\/[a-zA-Z0-9_./-]+$/.test(host)
      || checkedPath(host) !== host || !fs.statSync(host).isDirectory()
      || ![user, database].every(s => s && /^[a-zA-Z_][a-zA-Z0-9_]{0,62}$/.test(s))
      || !/^[1-9]\d{0,4}$/.test(port) || Number(port) > 65535) throw new Error();
  const result = spawnSync(binary, ["-X", "-w", "-qAt", "-P", "pager=off", "-v", "ON_ERROR_STOP=1"], {
    input: sql, timeout: 20_000, killSignal: "SIGKILL", maxBuffer: 8 * 1024 ** 2,
    env: {
      ...(binary === "/pg17/bin/psql" ? { LD_LIBRARY_PATH: "/pg17/lib" } : {}),
      PGHOST: host, PGPORT: port, PGDATABASE: database, PGUSER: user,
      PGPASSFILE: "/dev/null", PGCLIENTENCODING: "UTF8", PGCONNECT_TIMEOUT: "5",
      PGOPTIONS: "-csearch_path=pg_catalog -cdefault_transaction_read_only=on -cstatement_timeout=10000 -clock_timeout=2000",
    },
  });
  if (result.error || result.status !== 0) throw new Error();
  const rows = Object.fromEntries(tables.map(name => [name, []]));
  for (const line of new TextDecoder("utf8", { fatal: true }).decode(result.stdout).trim().split("\n")) {
    const [table, row] = parseJson(line);
    if (!tables.includes(table) || rows[table].length >= 1000) throw new Error();
    rows[table].push(row);
  }
  const { snapshot, ...data } = rows;
  if (snapshot.length !== 1 || !snapshot[0].exported_at || !data.projects.length) throw new Error();
  for (const records of Object.values(data)) {
    if (new Set(records.map(r => r.id)).size !== records.length) throw new Error();
    records.sort((a, b) => a.id < b.id ? -1 : a.id > b.id ? 1 : 0);
  }
  return { schema: "atrium.legacy.agentatrium.export.v1", exported_at: snapshot[0].exported_at, ...data };
}
