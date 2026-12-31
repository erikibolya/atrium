use super::{
    ApiResult, HashMap, HashSet, Index, Value, bounded, check, fields, invalid, json, linked,
    number, one, optional, rows, text,
};
use atrium_core::knowledge::{
    KnowledgeCaps, KnowledgeDocumentDraft, KnowledgeScope, validate_proposal_draft,
};

fn agent_task_metadata(t: &Value) -> ApiResult<()> {
    check(
        ["legacy_source", "legacy_session_id", "legacy_url"]
            .iter()
            .all(|k| t.get(k).is_none()),
    )?;
    // Earlier v1 plans only stored the projected status.
    if t.get("legacy_status").is_some() {
        let projected = match text(t, "legacy_status")? {
            "ready" | "running" => "backlog",
            original => original,
        };
        check(t["status"] == projected)?;
    }
    Ok(())
}

pub(super) fn tasks(p: &Value, idx: &Index, red: bool) -> ApiResult<()> {
    let tasks = rows(p, "tasks")?;
    let mut children = HashMap::new();
    let mut edges = HashMap::new();
    let mut incoming = HashMap::new();
    for t in tasks {
        fields(
            t,
            "id legacy_id dedupe_key project_id legacy_created_at legacy_updated_at title kind status priority max_attempts attempts_used infrastructure_attempts description acceptance_criteria retry_guidance role_key work_scope budget_usd legacy_completed_at parent_task_id depends_on_task_ids legacy_source legacy_session_id legacy_status legacy_url",
        )?;
        one(t, "status", "backlog blocked cancelled review done")?;
        one(t, "kind", "implementation audit design_study visual_task")?;
        check(
            !text(t, "title")?.trim().is_empty()
                && t["priority"]
                    .as_i64()
                    .is_some_and(|n| (-1_000_000..=1_000_000).contains(&n))
                && (1..=50).contains(&number(t, "max_attempts")?)
                && number(t, "attempts_used")? <= 1000
                && number(t, "infrastructure_attempts")? <= 1000,
        )?;
        for (k, n) in [
            ("title", 200),
            ("description", 16000),
            ("acceptance_criteria", 16000),
            ("retry_guidance", 16000),
            ("role_key", 64),
            ("work_scope", 128),
            ("legacy_status", 128),
            ("legacy_url", 4096),
        ] {
            bounded(t, k, n)?;
        }
        money(t, "budget_usd")?;
        if red {
            check(
                t["kind"] == "visual_task"
                    && t["legacy_source"] == "redline"
                    && t["legacy_session_id"] == t["legacy_id"]
                    && t.get("parent_task_id").is_none()
                    && t.get("depends_on_task_ids").is_none(),
            )?;
        } else {
            agent_task_metadata(t)?;
        }
        let id = text(t, "id")?;
        let mut links = HashSet::new();
        if t.get("parent_task_id").is_some() {
            let parent = text(linked(idx, t, "parent_task_id", "task")?, "id")?;
            *children.entry(parent).or_insert(0usize) += 1;
            links.insert(parent);
        }
        for dep in optional(t, "depends_on_task_ids")? {
            let dep = dep.as_str().ok_or_else(invalid)?;
            let (kind, target) = idx.get(dep).ok_or_else(invalid)?;
            check(*kind == "task" && target["project_id"] == t["project_id"] && links.insert(dep))?;
        }
        for target in &links {
            *incoming.entry(*target).or_insert(0usize) += 1;
        }
        edges.insert(id, links);
    }
    // Iterative to keep long task chains off the call stack.
    let mut ready: Vec<_> = edges
        .keys()
        .copied()
        .filter(|id| !incoming.contains_key(id))
        .collect();
    let mut visited = 0;
    while let Some(id) = ready.pop() {
        visited += 1;
        for target in &edges[id] {
            let n = incoming.get_mut(target).ok_or_else(invalid)?;
            *n -= 1;
            if *n == 0 {
                ready.push(*target);
            }
        }
    }
    check(visited == tasks.len())?;
    let mut goals = rows(p, "goals")?.iter();
    for t in tasks {
        if let Some(n) = children.get(text(t, "id")?) {
            check(
                goals.next()
                    == Some(
                        &json!({"task_id":t["id"],"legacy_id":t["legacy_id"],"project_id":t["project_id"],"title":t["title"],
                "dedupe_key":format!("{}:goal:{}",text(p,"source_system")?,text(t,"legacy_id")?),"child_count":n,"derived_status_rule":"children"}),
                    ),
            )?;
        }
    }
    check(goals.next().is_none())
}

fn money(v: &Value, k: &str) -> ApiResult<()> {
    check(
        v.get(k)
            .is_none_or(|x| x.as_f64().is_some_and(|n| (0.0..=1_000_000.0).contains(&n))),
    )
}

fn document(d: &Value, idx: &Index) -> ApiResult<Value> {
    fields(
        d,
        "id legacy_id dedupe_key project_id legacy_created_at legacy_updated_at scope role_key stable_key title summary body tags status source_status pinned citations",
    )?;
    check(
        d["status"] == "proposed"
            && text(d, "source_status")?.chars().count() <= 32
            && d.get("pinned").is_none_or(Value::is_boolean),
    )?;
    let mut tags = HashSet::new();
    for tag in optional(d, "tags")? {
        let tag = tag.as_str().ok_or_else(invalid)?;
        check(tag.chars().count() <= 64 && tags.insert(tag) && tags.len() <= 32)?;
    }
    for k in ["role_key", "stable_key", "summary"] {
        bounded(d, k, 1024)?;
    }
    if let Some(key) = d["stable_key"].as_str() {
        check(atrium_core::knowledge::is_valid_stable_key(key))?;
    }
    let mut citations = vec![];
    let refs = optional(d, "citations")?;
    check(refs.len() <= 16)?;
    for c in refs {
        fields(c, "kind reference label")?;
        bounded(c, "label", 256)?;
        let reference = text(c, "reference")?;
        match text(c, "kind")? {
            "url" => {}
            "project" => check(reference == d["project_id"])?,
            kind @ ("task" | "run") => {
                let (actual, row) = idx.get(reference).ok_or_else(invalid)?;
                check(kind == *actual && row["project_id"] == d["project_id"])?;
                // Runs remain in historical storage and have no live citation target.
                if kind == "run" {
                    continue;
                }
            }
            _ => return Err(invalid()),
        }
        citations.push(serde_json::from_value(c.clone()).map_err(|_| invalid())?);
    }
    let draft = KnowledgeDocumentDraft {
        stable_key: None,
        scope: KnowledgeScope::parse(text(d, "scope")?).ok_or_else(invalid)?,
        role_key: d["role_key"].as_str().map(str::to_owned),
        title: text(d, "title")?.to_owned(),
        summary: d["summary"].as_str().map(str::to_owned),
        body: text(d, "body")?.to_owned(),
        citations,
    };
    let doc = validate_proposal_draft(&draft, &KnowledgeCaps::default()).map_err(|_| invalid())?;
    Ok(
        json!({"id":d["id"],"project_id":d["project_id"],"scope":doc.scope.as_str(),"role_key":doc.role_key,
        "title":doc.title,"summary":doc.summary,"body":doc.body,"citations":doc.citations,"content_bytes":doc.content_bytes,"content_hash":doc.content_hash}),
    )
}

fn designs(p: &Value, idx: &Index, mapped: &HashSet<&str>) -> ApiResult<()> {
    for s in rows(p, "design_studies")? {
        fields(
            s,
            "id legacy_id dedupe_key project_id legacy_created_at legacy_updated_at task_id title brief status adapter_key variants decisions",
        )?;
        if s.get("task_id").is_some() {
            linked(idx, s, "task_id", "task")?;
        }
        one(
            s,
            "status",
            "draft brief_ready rendering awaiting_decision approved rejected",
        )?;
        check(text(s, "title")?.chars().count() <= 200)?;
        bounded(s, "brief", 16000)?;
        bounded(s, "adapter_key", 128)?;
        let mut variants = HashSet::new();
        for v in rows(s, "variants")? {
            fields(
                v,
                "id legacy_id dedupe_key round index name rationale content_hash status legacy_created_at",
            )?;
            one(v, "status", "pending ready approved rejected")?;
            check(
                text(v, "name")?.chars().count() <= 200
                    && (1..=1000).contains(&number(v, "round")?)
                    && number(v, "index")? <= 100,
            )?;
            bounded(v, "rationale", 4000)?;
            if v.get("content_hash").is_some() {
                crate::artifacts::storage::parse_content_hash(text(v, "content_hash")?)
                    .map_err(|_| invalid())?;
            }
            variants.insert(text(v, "id")?);
        }
        for d in rows(s, "decisions")? {
            fields(
                d,
                "id legacy_id dedupe_key decision variant_id feedback decided_by legacy_variant_hash legacy_created_at",
            )?;
            one(
                d,
                "decision",
                "approve_variant reject_variant approve_brief request_revision",
            )?;
            bounded(d, "feedback", 8000)?;
            bounded(d, "legacy_variant_hash", 128)?;
            if d.get("variant_id").is_some() {
                check(
                    d["decision"] != "approve_brief" && variants.contains(text(d, "variant_id")?),
                )?;
            } else {
                check(!text(d, "decision")?.ends_with("_variant"))?;
            }
            if d["decision"] == "request_revision" {
                check(!text(d, "feedback")?.trim().is_empty())?;
            }
            if d.get("decided_by").is_some() {
                check(mapped.contains(text(d, "decided_by")?))?;
            }
        }
    }
    Ok(())
}

pub(super) fn validate(p: &Value, idx: &Index, mapped: &HashSet<&str>) -> ApiResult<Vec<Value>> {
    // Each resolved AgentAtrium account must have a distinct target, even
    // when the accounts have no memberships in common.
    check(
        rows(p, "accounts")?
            .iter()
            .filter(|a| a["status"] == "mapped")
            .count()
            == mapped.len(),
    )?;
    for r in rows(p, "runs")? {
        fields(
            r,
            "id legacy_id dedupe_key project_id task_id status attempt branch_name commit_sha summary failure_reason feedback verify_command verify_exit_code verify_stdout verify_stderr prompt_excerpt started_at ended_at cost_usd tokens",
        )?;
        linked(idx, r, "task_id", "task")?;
        one(
            r,
            "status",
            "starting running waiting_for_approval succeeded failed timed_out cancelled",
        )?;
        check(
            (1..=10000).contains(&number(r, "attempt")?)
                && (r.get("tokens").is_none() || number(r, "tokens")? <= 1_000_000_000)
                && r.get("verify_exit_code").is_none_or(Value::is_i64),
        )?;
        money(r, "cost_usd")?;
        for (k, n) in [
            ("summary", 4000),
            ("feedback", 4000),
            ("failure_reason", 1000),
            ("prompt_excerpt", 2000),
            ("verify_stdout", 4000),
            ("verify_stderr", 4000),
            ("verify_command", 2048),
            ("branch_name", 255),
            ("commit_sha", 64),
        ] {
            bounded(r, k, n)?;
        }
    }
    for e in rows(p, "run_events")? {
        fields(
            e,
            "id legacy_id dedupe_key project_id task_id run_id type payload legacy_created_at",
        )?;
        let kind = text(e, "type")?;
        check(
            linked(idx, e, "run_id", "run")?["task_id"] == e["task_id"]
                && kind.len() <= 100
                && kind.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                && kind
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b))
                && e.get("payload").is_some()
                && e["payload"].to_string().len() <= 16384,
        )?;
    }
    designs(p, idx, mapped)?;
    for a in rows(p, "artifacts")? {
        check(a.get("capture_id").is_none() && a.get("round_id").is_none())?;
        let mut task = a.get("task_id");
        if task.is_some() {
            linked(idx, a, "task_id", "task")?;
        }
        if a.get("run_id").is_some() {
            let run = linked(idx, a, "run_id", "run")?;
            check(task.is_none_or(|id| id == &run["task_id"]))?;
            task = run.get("task_id");
        }
        if a.get("design_study_id").is_some() {
            let s = linked(idx, a, "design_study_id", "design_study")?;
            check(task.is_none_or(|id| s.get("task_id").is_none_or(|t| t == id)))?;
            if let Some(v) = a.get("legacy_variant_id") {
                check(rows(s, "variants")?.iter().any(|r| &r["legacy_id"] == v))?;
            }
        } else {
            check(a.get("legacy_variant_id").is_none())?;
        }
    }
    rows(p, "knowledge_documents")?
        .iter()
        .map(|d| document(d, idx))
        .collect()
}
