//! Independent checks for the server's v1 projections. Even an empty table
//! must be present. Process in dependency order, regardless of manifest order.
use std::collections::{BTreeMap, BTreeSet};

use atrium_contracts::capture::AnnotationShape;
use atrium_contracts::migration::export::{ExportArtifact, ExportManifest};
use atrium_core::redaction::redact_text;
use serde::de::{Error, IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use uuid::Uuid;

use super::{Result, invalid, parse};

#[rustfmt::skip]
pub(super) const TABLES: &[(&str, &str)] = &[
    ("projects", "id name description status created_by created_at updated_at archived_at"),
    ("project_memberships", "project_id account_id role created_at updated_at"),
    ("roles", "id project_id key name status system"),
    ("tasks", "id project_id parent_id title description kind status priority role_key acceptance_criteria attempts_used revision created_by created_at updated_at"),
    ("task_dependencies", "project_id task_id depends_on_task_id created_at"),
    ("runs", "id project_id task_id attempt_number status failure_class failure_reason verify_exit_code tokens_in tokens_out cost_usd started_at finished_at created_at"),
    ("events", "seq event_id project_id task_id run_id type schema_version occurred_at"),
    ("legacy_runs", "id project_id task_id status attempt started_at ended_at cost_usd tokens verify_exit_code"),
    ("legacy_run_events", "event_id project_id task_id run_id type occurred_at"),
    ("budget_limits", "id project_id task_id scope limit_micros limit_tokens revision"),
    ("spend_ledger", "id project_id task_id run_id cost_micros tokens_in tokens_out"),
    ("knowledge_documents", "id project_id scope role_key status origin title summary body version revision created_by approved_by approved_at created_at"),
    ("artifact_refs", "artifact_id project_id task_id run_id created_at declared_media_type"),
    ("visual_captures", "id project_id task_id run_id round_id kind source media_artifact_id media_width media_height duration_ms summary submitted_at"),
    ("visual_rounds", "id project_id task_id run_id capture_id kind round_number summary submitted_at"),
    ("visual_annotations", "id capture_id round_id ordinal shape_type time_at_ms time_start_ms time_end_ms geometry note created_at"),
    ("visual_round_artifacts", "round_id ordinal kind artifact_id"),
];

// Derived DTOs reject repeated struct fields, but serde maps silently keep
// the last value. Check the original bytes before conversion loses evidence.
struct UniqueKeys;

impl<'de> Visitor<'de> for UniqueKeys {
    type Value = Self;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("object with distinct keys")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Self, A::Error> {
        let mut keys = BTreeSet::new();
        while let Some(key) = map.next_key::<String>()? {
            if !keys.insert(key) {
                return Err(A::Error::custom("duplicate key"));
            }
            map.next_value::<IgnoredAny>()?;
        }
        Ok(self)
    }
}

impl<'de> Deserialize<'de> for UniqueKeys {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        d.deserialize_map(Self)
    }
}

#[derive(Deserialize)]
struct Counts {
    #[serde(rename = "counts")]
    _counts: UniqueKeys,
}

pub(super) fn check_counts(data: &[u8]) -> Result<()> {
    parse::<Counts>(data).map(|_| ())
}

pub(super) fn check_maps(data: &[u8]) -> Result<()> {
    #[derive(Deserialize)]
    struct Wire {
        #[serde(rename = "manifest")]
        _manifest: Counts,
        #[serde(rename = "files")]
        _files: UniqueKeys,
    }
    parse::<Wire>(data).map(|_| ())
}

fn id(value: &Value) -> Result<Uuid> {
    let text = value.as_str().ok_or_else(invalid)?;
    let uuid = Uuid::parse_str(text).map_err(|_| invalid())?;
    if uuid.is_nil() || uuid.to_string() != text {
        return Err(invalid());
    }
    Ok(uuid)
}

fn optional(value: &Value) -> Result<Option<Uuid>> {
    (!value.is_null()).then(|| id(value)).transpose()
}

fn fields(row: &Value, table: &str, columns: &str) -> Result<()> {
    // row_to_json includes nullable columns as explicit JSON nulls.
    let fields = row.as_object().ok_or_else(invalid)?;
    // The only optional column in v1 is checked against legacy_runs in record().
    let history = table == "artifact_refs" && fields.contains_key("legacy_run_id");
    if fields.len() != columns.split_ascii_whitespace().count() + usize::from(history) {
        return Err(invalid());
    }
    for name in columns.split_ascii_whitespace() {
        let value = fields.get(name).ok_or_else(invalid)?;
        if name == "geometry" {
            let shape: AnnotationShape =
                serde_json::from_value(value.clone()).map_err(|_| invalid())?;
            if row["shape_type"] != value["type"]
                || serde_json::to_value(shape).map_err(|_| invalid())? != *value
            {
                return Err(invalid());
            }
        } else if value.is_array() || value.is_object() {
            return Err(invalid());
        } else if let Some(text) = value.as_str()
            && Uuid::parse_str(text).is_err()
            && redact_text(text) != text
        {
            return Err(invalid());
        }
    }
    Ok(())
}

fn ordinal(row: &Value) -> Result<u64> {
    row["ordinal"]
        .as_u64()
        .filter(|&n| i32::try_from(n).is_ok())
        .ok_or_else(invalid)
}

type Scope = (Option<Uuid>, Option<Uuid>);

struct Capture {
    id: Uuid,
    round: Uuid,
    scope: Scope,
    width: u64,
    height: u64,
}

#[derive(Default)]
pub(super) struct Snapshot {
    tasks: BTreeSet<Uuid>,
    runs: BTreeMap<Uuid, Uuid>,
    legacy_runs: BTreeMap<Uuid, Uuid>,
    references: BTreeMap<Uuid, (Scope, bool)>,
    captures: BTreeMap<Uuid, (Uuid, Scope)>,
    screenshots: BTreeMap<Uuid, Vec<Capture>>,
    rounds: BTreeMap<Uuid, Uuid>,
    links: BTreeSet<(Uuid, Uuid)>,
}

impl Snapshot {
    pub(super) fn table(
        &mut self,
        manifest: &ExportManifest,
        table: &str,
        columns: &str,
        data: &[u8],
    ) -> Result<()> {
        let mut keys = BTreeSet::new();
        let mut annotation_ordinals = BTreeSet::new();
        let mut parents = BTreeSet::new();
        let mut remaining = manifest.counts[table];
        for line in data.split_inclusive(|b| *b == b'\n') {
            remaining = remaining.checked_sub(1).ok_or_else(invalid)?;
            if !line.ends_with(b"\n") || line.len() > 262_145 {
                return Err(invalid());
            }
            parse::<UniqueKeys>(line)?;
            let row: Value = parse(line)?;
            fields(&row, table, columns)?;
            if table == "projects" {
                if id(&row["id"])? != manifest.project_id || row["name"] != manifest.project_name {
                    return Err(invalid());
                }
            } else if !matches!(table, "visual_annotations" | "visual_round_artifacts")
                && id(&row["project_id"])? != manifest.project_id
            {
                return Err(invalid());
            }
            let key = match table {
                "project_memberships" => id(&row["account_id"])?,
                "events" | "legacy_run_events" => id(&row["event_id"])?,
                "artifact_refs" => id(&row["artifact_id"])?,
                "task_dependencies" => id(&row["task_id"])?,
                "visual_round_artifacts" => id(&row["round_id"])?,
                _ => id(&row["id"])?,
            };
            let secondary = match table {
                "task_dependencies" => {
                    let other = id(&row["depends_on_task_id"])?;
                    if other == key || !self.tasks.contains(&other) {
                        return Err(invalid());
                    }
                    other.as_u128()
                }
                "visual_round_artifacts" => u128::from(ordinal(&row)?),
                "visual_annotations" => {
                    let capture = id(&row["capture_id"])?;
                    if !annotation_ordinals.insert((capture, ordinal(&row)?)) {
                        return Err(invalid());
                    }
                    capture.as_u128()
                }
                _ => 0,
            };
            if !keys.insert((key, secondary)) {
                return Err(invalid());
            }
            if let Some(parent) = optional(&row["parent_id"])? {
                if parent == key {
                    return Err(invalid());
                }
                parents.insert(parent);
            }
            self.record(table, key, &row)?;
        }
        if remaining != 0
            || !parents.is_subset(&self.tasks)
            || (table == "visual_rounds"
                && self
                    .captures
                    .iter()
                    .any(|(capture, (round, _))| self.rounds.get(round) != Some(capture)))
        {
            return Err(invalid());
        }
        Ok(())
    }

    fn record(&mut self, table: &str, key: Uuid, row: &Value) -> Result<()> {
        let task = optional(&row["task_id"])?;
        let run = optional(&row["run_id"])?;
        let runs = if table == "legacy_run_events" {
            &self.legacy_runs
        } else {
            &self.runs
        };
        if task.is_some_and(|t| !self.tasks.contains(&t))
            || run.is_some_and(|r| runs.get(&r).is_none_or(|t| task.is_some_and(|id| id != *t)))
            || (table == "legacy_run_events" && (task.is_none() || run.is_none()))
            || (table == "spend_ledger" && task.is_none())
        {
            return Err(invalid());
        }
        match table {
            "tasks" => {
                self.tasks.insert(key);
            }
            "runs" => {
                self.runs.insert(key, task.ok_or_else(invalid)?);
            }
            "legacy_runs" => {
                self.legacy_runs.insert(key, task.ok_or_else(invalid)?);
            }
            "artifact_refs" => {
                if let Some(legacy) = row.get("legacy_run_id") {
                    let archived_task = self.legacy_runs.get(&id(legacy)?).ok_or_else(invalid)?;
                    if run.is_some() || task != Some(*archived_task) {
                        return Err(invalid());
                    }
                }
                self.references.insert(
                    key,
                    ((task, run), row["declared_media_type"] == "image/png"),
                );
            }
            "visual_captures" => {
                let media = id(&row["media_artifact_id"])?;
                if !self.references.contains_key(&media) {
                    return Err(invalid());
                }
                let round = id(&row["round_id"])?;
                self.captures.insert(key, (round, (task, run)));
                if row["kind"] == "screenshot"
                    && matches!(row["source"].as_str(), Some("desktop" | "extension"))
                {
                    self.screenshots.entry(media).or_default().push(Capture {
                        id: key,
                        round,
                        scope: (task, run),
                        width: row["media_width"].as_u64().ok_or_else(invalid)?,
                        height: row["media_height"].as_u64().ok_or_else(invalid)?,
                    });
                }
            }
            "visual_rounds" => {
                let capture = id(&row["capture_id"])?;
                let (original, scope) = self.captures.get(&capture).ok_or_else(invalid)?;
                // Later attachments can associate the capture with another task.
                if key == *original && (task, run) != *scope {
                    return Err(invalid());
                }
                self.rounds.insert(key, capture);
            }
            "visual_annotations" => {
                if self.rounds.get(&id(&row["round_id"])?) != Some(&id(&row["capture_id"])?) {
                    return Err(invalid());
                }
            }
            "visual_round_artifacts" => {
                let artifact = id(&row["artifact_id"])?;
                if !self.rounds.contains_key(&key) || !self.references.contains_key(&artifact) {
                    return Err(invalid());
                }
                if row["kind"] == "screenshot" {
                    self.links.insert((key, artifact));
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn media(&self, artifact: &ExportArtifact, bytes: &[u8]) -> Result<()> {
        let key = artifact.artifact_id;
        let (scope, true) = self.references.get(&key).ok_or_else(invalid)? else {
            return Err(invalid());
        };
        let captures = self.screenshots.get(&key).ok_or_else(invalid)?;
        let capture = captures
            .iter()
            .find(|c| {
                c.scope == *scope
                    && self.rounds.get(&c.round) == Some(&c.id)
                    // Legacy imports have no visual_round_artifacts link.
                    && (artifact.kind == "screenshot" || self.links.contains(&(c.round, key)))
            })
            .ok_or_else(invalid)?;
        png(bytes, capture.width, capture.height)
    }
}

// PNG uses the IEEE CRC-32 of the chunk type and payload (not its length).
fn chunk_crc(data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut i = 0u32;
        while i < 256 {
            let mut crc = i;
            let mut bit = 0;
            while bit < 8 {
                crc = (crc >> 1) ^ if crc & 1 == 0 { 0 } else { 0xedb8_8320 };
                bit += 1;
            }
            table[i as usize] = crc;
            i += 1;
        }
        table
    };
    !data.iter().fold(u32::MAX, |crc, &b| {
        (crc >> 8) ^ TABLE[((crc ^ u32::from(b)) & 255) as usize]
    })
}

// Check framing and per-chunk CRCs independently of the manifest digest.
// Pixel decoding remains the server's responsibility.
fn png(bytes: &[u8], width: u64, height: u64) -> Result<()> {
    let mut rest = bytes
        .strip_prefix(b"\x89PNG\r\n\x1a\n")
        .ok_or_else(invalid)?;
    let mut first = true;
    let mut data = false;
    loop {
        let header = rest.get(..8).ok_or_else(invalid)?;
        let length = u32::from_be_bytes(header[..4].try_into().map_err(|_| invalid())?) as usize;
        let chunk = rest
            .get(..length.checked_add(12).ok_or_else(invalid)?)
            .ok_or_else(invalid)?;
        if chunk_crc(&chunk[4..8 + length]).to_be_bytes() != chunk[8 + length..] {
            return Err(invalid());
        }
        rest = &rest[chunk.len()..];
        match &header[4..] {
            b"IHDR" if first && length == 13 => {
                if width == 0
                    || height == 0
                    || width.saturating_mul(height) > 32_000_000
                    || chunk[8..12] != width.to_be_bytes()[4..]
                    || chunk[12..16] != height.to_be_bytes()[4..]
                    || chunk[18..21] != [0, 0, 0]
                {
                    return Err(invalid());
                }
                first = false;
            }
            _ if first => return Err(invalid()),
            b"IDAT" => data |= length != 0,
            b"PLTE" | b"tRNS" | b"sRGB" | b"gAMA" | b"pHYs" | b"cHRM" => {}
            b"IEND" if data && rest.is_empty() && length == 0 => break,
            _ => return Err(invalid()),
        }
    }
    for run in bytes
        .split(|b| !b.is_ascii_graphic() && *b != b' ')
        .filter(|run| run.len() >= 8)
    {
        let text = std::str::from_utf8(run).map_err(|_| invalid())?;
        if text.len() > 4096 || redact_text(text) != text {
            return Err(invalid());
        }
    }
    Ok(())
}
