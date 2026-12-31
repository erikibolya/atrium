//! Independent checks over untrusted converter output. Neither a matching
//! digest nor an authenticated operator establishes referential integrity.
use super::{ApiResult, Value, check, invalid};
use crate::artifacts::storage::{content_sha256, parse_content_hash, storage_key_for};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

mod history;
mod visual;

const COLLECTIONS: &[&str] = &[
    "accounts",
    "memberships",
    "projects",
    "tasks",
    "goals",
    "knowledge_documents",
    "runs",
    "run_events",
    "design_studies",
    "artifacts",
    "captures",
    "rounds",
    "annotations",
];
const NS: &str = "atrium.legacy-import.v1";
const PAYLOAD: &str = "atrium.legacy-import.payload.v1";
const MANIFEST: &str = "atrium.legacy-import.artifact-manifest.v1";
const COMMON: &str = "schema source_system source_schema source_exported_at";

pub(super) struct Batch {
    pub plan: Value,
    pub payload: Value,
    pub documents: Vec<Value>,
    pub blobs: BTreeMap<String, (usize, String)>,
}

pub(super) fn text<'a>(v: &'a Value, k: &str) -> ApiResult<&'a str> {
    v[k].as_str().ok_or_else(invalid)
}
pub(super) fn rows<'a>(v: &'a Value, k: &str) -> ApiResult<&'a [Value]> {
    v[k].as_array().map(Vec::as_slice).ok_or_else(invalid)
}
fn optional<'a>(v: &'a Value, k: &str) -> ApiResult<&'a [Value]> {
    if v.get(k).is_some() {
        rows(v, k)
    } else {
        Ok(&[])
    }
}
fn number(v: &Value, k: &str) -> ApiResult<usize> {
    v[k].as_u64()
        .filter(|n| *n <= 9_007_199_254_740_991)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(invalid)
}
fn one(v: &Value, k: &str, values: &str) -> ApiResult<()> {
    let s = text(v, k)?;
    check(values.split_whitespace().any(|a| a == s))
}
fn bounded(v: &Value, k: &str, n: usize) -> ApiResult<()> {
    if v.get(k).is_some() {
        check(text(v, k)?.chars().count() <= n)?;
    }
    Ok(())
}
fn timestamp(s: &str) -> bool {
    s.len() == 24
        && s.ends_with('Z')
        && s.as_bytes()[10] == b'T'
        && s.as_bytes()[19] == b'.'
        && OffsetDateTime::parse(s, &Rfc3339).is_ok()
}
fn fields(v: &Value, allowed: &str) -> ApiResult<()> {
    for (k, x) in v.as_object().ok_or_else(invalid)? {
        check(allowed.split_whitespace().any(|s| s == k))?;
        if k.ends_with("_at") {
            check(x.as_str().is_some_and(timestamp))?;
        }
    }
    Ok(())
}
fn legacy(s: &str, max: usize) -> bool {
    s.len() <= max
        && s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:@/-".contains(&b))
        && !s.contains("..")
        && !s.contains("//")
}
fn identity(source: &str, kind: &str, key: &str) -> Uuid {
    let hash = Sha256::digest(format!("{NS}\0{source}\0{kind}\0{key}"));
    let mut bytes = [0; 16];
    bytes[..6].copy_from_slice(&1_767_225_600_000_u64.to_be_bytes()[2..]);
    bytes[6..].copy_from_slice(&hash[..10]);
    bytes[6] = 0x70 | (bytes[6] & 15);
    bytes[8] = 0x80 | (bytes[8] & 63);
    Uuid::from_bytes(bytes)
}

type Index<'a> = HashMap<&'a str, (&'a str, &'a Value)>;
fn linked<'a>(idx: &Index<'a>, v: &Value, key: &str, kind: &str) -> ApiResult<&'a Value> {
    let (actual, row) = idx.get(text(v, key)?).ok_or_else(invalid)?;
    check(*actual == kind && row["project_id"] == v["project_id"])?;
    Ok(row)
}
fn identities<'a>(p: &'a Value, plan: &Value) -> ApiResult<Index<'a>> {
    let source = text(p, "source_system")?;
    let mut idx = Index::new();
    let mut expected = BTreeMap::new();
    let mut add = |v: &'a Value, kind: &'static str, parent: Option<&str>| -> ApiResult<()> {
        let id = text(v, "id")?;
        let old = text(v, "legacy_id")?;
        let composite = source == "redline" && matches!(kind, "annotation" | "artifact");
        check(legacy(old, if composite { 200 } else { 160 }))?;
        let key = parent.map_or_else(|| old.to_owned(), |s| format!("{s}:{old}"));
        let dedupe = format!("{source}:{kind}:{key}");
        check(
            identity(source, kind, &key).to_string() == id
                && v["dedupe_key"] == dedupe
                && idx.insert(id, (kind, v)).is_none(),
        )?;
        let entry = json!({"source_system":source,"entity_kind":kind,"legacy_id":key,"atrium_id":id,"dedupe_key":dedupe});
        expected.insert((kind, key), entry);
        Ok(())
    };
    for &name in COLLECTIONS {
        let list = rows(p, name)?;
        super::scan::unstructured(&p[name])?;
        check(list.len() <= 10_000)?;
        if matches!(name, "accounts" | "memberships" | "goals") {
            continue;
        }
        let kind = if name == "design_studies" {
            "design_study"
        } else {
            name.trim_end_matches('s')
        };
        for row in list {
            add(row, kind, None)?;
            if name == "design_studies" {
                for (field, child_kind) in [
                    ("variants", "design_variant"),
                    ("decisions", "design_decision"),
                ] {
                    for child in rows(row, field)? {
                        add(child, child_kind, Some(text(row, "legacy_id")?))?;
                    }
                }
            }
        }
    }
    check(idx.len() <= 10_000 && expected.values().eq(rows(plan, "id_map")?))?;
    for &name in COLLECTIONS {
        if !matches!(name, "accounts" | "projects" | "annotations") {
            for v in rows(p, name)? {
                check(matches!(
                    idx.get(text(v, "project_id")?),
                    Some(("project", _))
                ))?;
            }
        }
    }
    Ok(idx)
}

fn accounts<'a>(p: &'a Value, idx: &Index) -> ApiResult<HashSet<&'a str>> {
    let src = text(p, "source_system")?;
    let mut accounts = HashMap::new();
    let mut mapped = HashSet::new();
    for a in rows(p, "accounts")? {
        fields(
            a,
            "legacy_id legacy_dedupe_key email display_name legacy_global_role status mapped_account_id legacy_created_at",
        )?;
        let key = text(a, "legacy_id")?;
        check(
            legacy(key, 160)
                && a["legacy_dedupe_key"] == format!("{src}:account:{key}")
                && text(a, "display_name")?.chars().count() <= 120,
        )?;
        bounded(a, "email", 320)?;
        one(a, "legacy_global_role", "member owner admin")?;
        let id = if a["status"] == "mapped" {
            let id = text(a, "mapped_account_id")?;
            check(atrium_core::knowledge::is_canonical_uuid_v7(id))?;
            mapped.insert(id);
            Some(id)
        } else {
            check(
                a["status"] == "unmapped_disabled"
                    && a.get("mapped_account_id") == Some(&Value::Null),
            )?;
            None
        };
        check(accounts.insert(key, id).is_none())?;
    }
    let mut members = HashMap::new();
    let mut keys = HashSet::new();
    for m in rows(p, "memberships")? {
        fields(
            m,
            "legacy_project_id legacy_account_id project_id account_id dedupe_key status role",
        )?;
        let project = text(m, "project_id")?;
        let account = text(m, "account_id")?;
        let old = text(m, "legacy_account_id")?;
        let old_project = text(m, "legacy_project_id")?;
        one(m, "role", "manager member tester viewer")?;
        check(
            m["status"] == "mapped"
                && idx[project].1["legacy_id"] == old_project
                && accounts.get(old) == Some(&Some(account))
                && members
                    .insert((project, account), text(m, "role")?)
                    .is_none()
                && keys.insert(text(m, "dedupe_key")?)
                && m["dedupe_key"] == format!("{src}:membership:{old_project}:{old}"),
        )?;
    }
    let mut slugs = HashSet::new();
    for project in rows(p, "projects")? {
        fields(
            project,
            "id legacy_id dedupe_key legacy_created_at legacy_updated_at name slug description default_branch repository_url verify_command review_policy status legacy_archived_at legacy_owner_account_id",
        )?;
        let slug = text(project, "slug")?;
        check(
            slugs.insert(slug)
                && slug.len() <= 80
                && slug.split('-').all(|s| {
                    !s.is_empty()
                        && s.bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                }),
        )?;
        check(!text(project, "name")?.trim().is_empty())?;
        for (k, n) in [
            ("name", 120),
            ("description", 4000),
            ("verify_command", 2048),
            ("repository_url", 4096),
        ] {
            bounded(project, k, n)?;
        }
        let branch = text(project, "default_branch")?;
        check(
            !branch.is_empty()
                && branch.len() <= 120
                && !branch.starts_with(['.', '/'])
                && !branch.contains("..")
                && branch
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b)),
        )?;
        one(project, "status", "active archived")?;
        one(project, "review_policy", "human_approval full_autonomy")?;
        if project.get("legacy_owner_account_id").is_some()
            && let Some(id) = accounts
                .get(text(project, "legacy_owner_account_id")?)
                .ok_or_else(invalid)?
        {
            check(members.get(&(text(project, "id")?, *id)) == Some(&"manager"))?;
        }
    }
    Ok(mapped)
}

fn manifest(p: &Value, m: &Value) -> ApiResult<BTreeMap<String, (usize, String)>> {
    check(p["artifacts"] == m["artifacts"])?;
    let mut blobs = BTreeMap::new();
    let mut total = 0;
    for a in rows(p, "artifacts")? {
        fields(
            a,
            "id legacy_id dedupe_key project_id task_id run_id capture_id round_id kind filename mime size_bytes sha256 storage_key design_study_id legacy_variant_id legacy_created_at",
        )?;
        let name = text(a, "filename")?;
        check(
            !name.is_empty()
                && name.len() <= 120
                && !name.starts_with('.')
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)),
        )?;
        crate::artifacts::storage::validate_kind(text(a, "kind")?).map_err(|_| invalid())?;
        let hash = text(a, "sha256")?;
        let hex = parse_content_hash(hash).map_err(|_| invalid())?;
        let size = number(a, "size_bytes")?;
        check(a["storage_key"] == storage_key_for(hex) && size > 0 && size <= super::MEDIA)?;
        let item = (size, text(a, "mime")?.to_owned());
        if let Some(old) = blobs.insert(hash.to_owned(), item.clone()) {
            check(old == item)?;
        } else {
            total += size;
        }
        check(total <= super::MEDIA)?;
    }
    let mut seen = HashSet::new();
    for b in rows(m, "blobs")? {
        let hash = text(b, "sha256")?;
        let (size, _) = blobs.get(hash).ok_or_else(invalid)?;
        let key = storage_key_for(&hash[7..]);
        check(
            seen.insert(hash)
                && b == &json!({"sha256":hash,"size_bytes":size,"storage_key":key,"path":format!("artifacts/{key}")}),
        )?;
    }
    check(
        seen.len() == blobs.len()
            && m["counts"]
                == json!({"artifacts":rows(p,"artifacts")?.len(),"blobs":blobs.len(),"total_bytes":total}),
    )?;
    Ok(blobs)
}

fn counts(plan: &Value, p: &Value, m: &Value, red: bool) -> ApiResult<()> {
    let warnings = rows(plan, "warnings")?;
    for w in warnings {
        fields(w, "code entity legacy_id path detail")?;
        for (k, n) in [
            ("code", 128),
            ("entity", 64),
            ("legacy_id", 321),
            ("path", 512),
        ] {
            check(text(w, k)?.chars().count() <= n)?;
        }
        bounded(w, "detail", 128)?;
    }
    let skipped = |code: &str| warnings.iter().filter(|w| w["code"] == code).count();
    let mut want = json!({});
    for &name in COLLECTIONS {
        want[name] = json!(rows(p, name)?.len());
    }
    let accounts = rows(p, "accounts")?;
    let mapped = accounts.iter().filter(|a| a["status"] == "mapped").count();
    want["accounts"] = json!({"mapped":mapped,"unmapped":accounts.len()-mapped});
    want["memberships"] = json!({"mapped":rows(p,"memberships")?.len(),"skipped":skipped("unmapped_account_membership_skipped")});
    let docs = rows(p, "knowledge_documents")?.len();
    let omitted =
        skipped("knowledge_noncurrent_skipped") + skipped("knowledge_role_scope_unsupported");
    want["knowledge_documents"] = json!({"proposed":docs,"active":0,"skipped":omitted});
    want["artifact_bytes"] = m["counts"]["total_bytes"].clone();
    want["artifact_blobs"] = m["counts"]["blobs"].clone();
    want["warnings"] = json!(warnings.len());
    fields(&plan["counts"], "source import")?;
    let source = &plan["counts"]["source"];
    check(source["projects"] == want["projects"])?;
    if red {
        fields(source, "projects sessions files annotations")?;
        let files = rows(p, "artifacts")?
            .iter()
            .filter(|a| !a["kind"].as_str().is_some_and(|s| s.starts_with("legacy_")))
            .count();
        check(
            source["sessions"] == want["tasks"]
                && number(source, "annotations")? >= rows(p, "annotations")?.len()
                && source["files"] == files + skipped("unsupported_file_role_skipped"),
        )?;
    } else {
        fields(
            source,
            "projects roles accounts memberships tasks runs run_events knowledge_documents design_studies artifacts",
        )?;
        for k in [
            "accounts",
            "tasks",
            "runs",
            "run_events",
            "design_studies",
            "artifacts",
        ] {
            check(source[k] == rows(p, k)?.len())?;
        }
        number(source, "roles")?;
        // Each source row was emitted, skipped or merged. The converter
        // can also synthesize at most one membership per project owner.
        let outcomes = rows(p, "memberships")?.len()
            + skipped("unmapped_account_membership_skipped")
            + skipped("duplicate_membership_merged");
        let owners = rows(p, "projects")?
            .iter()
            .filter(|project| project.get("legacy_owner_account_id").is_some())
            .count();
        let raw = number(source, "memberships")?;
        check(raw <= outcomes && outcomes - raw <= owners)?;
        check(source["knowledge_documents"] == docs + omitted)?;
        for k in ["variants", "decisions"] {
            let mut n = 0;
            for s in rows(p, "design_studies")? {
                n += rows(s, k)?.len();
            }
            want[format!("design_{k}")] = json!(n);
        }
        want["design_decisions_skipped"] = json!(skipped("legacy_design_decision_skipped"));
    }
    check(plan["counts"]["import"] == want)
}

fn envelope(plan: &Value, p: &Value, m: &Value, red: bool) -> ApiResult<()> {
    let src = text(p, "source_system")?;
    check(
        (red || src == "agentatrium")
            && p["id_namespace"] == NS
            && p["source_schema"] == format!("atrium.legacy.{src}.export.v1")
            && timestamp(text(p, "source_exported_at")?),
    )?;
    for k in ["source_system", "source_schema", "source_exported_at"] {
        check(plan[k] == p[k] && m[k] == p[k])?;
    }
    fields(
        p,
        &format!("{COMMON} policy id_namespace {}", COLLECTIONS.join(" ")),
    )?;
    fields(m, &format!("{COMMON} artifacts blobs counts"))?;
    fields(
        plan,
        &format!(
            "{COMMON} deterministic import_format options counts redactions warnings id_map outputs"
        ),
    )?;
    check(
        plan["schema"] == "atrium.legacy-import.plan.v1"
            && plan["deterministic"] == true
            && p["schema"] == PAYLOAD
            && m["schema"] == MANIFEST
            && plan["import_format"]
                == json!({"payload_schema":PAYLOAD,"artifact_manifest_schema":MANIFEST}),
    )?;
    let options = &plan["options"];
    check(
        options
            == &json!({"knowledge_activation":null,"user_map_entries":number(options,"user_map_entries")?}),
    )?;
    let mut policy = json!({"knowledge_default_status":"proposed","task_active_statuses_not_autoqueued":true,"legacy_secrets_stripped":true,"legacy_host_paths_omitted":true});
    if red {
        policy["accounts"] = json!("existing_accounts_only_user_map_no_passwords_no_login_created");
        policy["memberships"] = json!("not_imported_owner_sets_memberships_manually");
        policy["redline_sessions"] =
            json!("tasks_plus_visual_capture_intake_round_annotations_artifacts");
    } else {
        policy["accounts"] = json!("map_existing_by_user_map_only_unmapped_disabled_no_passwords");
        policy["memberships"] = json!("least_privilege_mapped_or_skipped");
        policy["knowledge_activation"] = Value::Null;
    }
    check(p["policy"] == policy)?;
    let r = &plan["redactions"];
    fields(
        r,
        "secret_patterns total secret_fields_dropped secret_pattern_matches host_paths_redacted strings_redacted",
    )?;
    let patterns = &r["secret_patterns"];
    fields(
        patterns,
        "private_key authorization_header cookie_header database_url url_credentials file_url token_prefix jwt aws_access_key api_key key_value json_secret_value generic_assignment",
    )?;
    let mut matches = 0;
    for key in patterns.as_object().ok_or_else(invalid)?.keys() {
        matches += number(patterns, key)?;
    }
    number(r, "strings_redacted")?;
    check(
        number(r, "secret_pattern_matches")? == matches
            && number(r, "total")?
                == matches
                    + number(r, "secret_fields_dropped")?
                    + number(r, "host_paths_redacted")?,
    )
}

pub(super) fn parse(plan: &[u8], payload: &[u8], manifest_bytes: &[u8]) -> ApiResult<Batch> {
    let plan = super::scan::canonical(plan)?;
    check(
        plan["outputs"]
            == json!({"plan_file":"import-plan.json","payload_file":"import-payload.json","artifact_manifest_file":"artifact-manifest.json",
        "payload_sha256":content_sha256(payload),"artifact_manifest_sha256":content_sha256(manifest_bytes)}),
    )?;
    let p = super::scan::canonical(payload)?;
    let m = super::scan::canonical(manifest_bytes)?;
    let red = p["source_system"] == "redline";
    envelope(&plan, &p, &m, red)?;
    check(!rows(&p, "projects")?.is_empty())?;
    let idx = identities(&p, &plan)?;
    let mapped = accounts(&p, &idx)?;
    // One map entry can match multiple legacy aliases, but only one target.
    check(mapped.len() <= number(&plan["options"], "user_map_entries")?)?;
    let blobs = manifest(&p, &m)?;
    history::tasks(&p, &idx, red)?;
    let documents = if red {
        for k in [
            "memberships",
            "runs",
            "run_events",
            "design_studies",
            "knowledge_documents",
        ] {
            check(rows(&p, k)?.is_empty())?;
        }
        visual::validate(&p, &idx, &mapped)?;
        vec![]
    } else {
        for k in ["captures", "rounds", "annotations"] {
            check(rows(&p, k)?.is_empty())?;
        }
        history::validate(&p, &idx, &mapped)?
    };
    counts(&plan, &p, &m, red)?;
    Ok(Batch {
        plan,
        payload: p,
        documents,
        blobs,
    })
}
