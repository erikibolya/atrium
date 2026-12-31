use super::{
    ApiResult, HashMap, HashSet, Index, Value, check, fields, invalid, json, linked, one, rows,
    text, timestamp,
};
use atrium_contracts::{validation::Validate, visual::CaptureUploadMetadata};

fn ordinal(s: &str) -> ApiResult<u32> {
    let n = s.parse::<u32>().map_err(|_| invalid())?;
    check(s.len() <= 9 && n.to_string() == s)?;
    Ok(n)
}

fn metadata(c: &Value, idx: &Index, seen: &mut HashSet<String>) -> ApiResult<()> {
    let mut input = c.clone();
    let obj = input.as_object_mut().ok_or_else(invalid)?;
    for k in [
        "id",
        "legacy_id",
        "dedupe_key",
        "project_id",
        "round_id",
        "created_by",
        "created_at",
        "legacy_times",
        "trace_artifact_id",
    ] {
        obj.remove(k);
    }
    let media = input["media"].as_object_mut().ok_or_else(invalid)?;
    for k in ["artifact_id", "sha256", "mime", "size_bytes"] {
        media.remove(k);
    }
    let mut pin = 0;
    for a in input["annotations"].as_array_mut().ok_or_else(invalid)? {
        let id = text(a, "id")?;
        check(
            idx.get(id)
                .is_some_and(|(k, r)| *k == "annotation" && *r == a)
                && seen.insert(id.to_owned()),
        )?;
        ordinal(
            text(a, "legacy_id")?
                .strip_prefix(&format!("{}:annotation:", text(c, "legacy_id")?))
                .ok_or_else(invalid)?,
        )?;
        let shape = match text(a, "type")? {
            "rectangle" | "ellipse" => "x y width height",
            "pin" => {
                pin += 1;
                check(a["number"] == pin)?;
                "x y number"
            }
            "arrow" => "from to",
            "freehand" => {
                check(a["closed"] == false)?;
                "points closed"
            }
            _ => return Err(invalid()),
        };
        check(a["style"]["opacity"] == 1 && a.to_string().len() <= 48000)?;
        fields(
            a,
            &format!("id type legacy_id dedupe_key style time note {shape}"),
        )?;
        let obj = a.as_object_mut().ok_or_else(invalid)?;
        obj.remove("legacy_id");
        obj.remove("dedupe_key");
    }
    let input: CaptureUploadMetadata = serde_json::from_value(input).map_err(|_| invalid())?;
    check(input.validation_issues().is_empty())
}

fn media(c: &Value, r: &Value, ordered: &[(u32, &Value)]) -> ApiResult<()> {
    let m = &c["media"];
    fields(
        m,
        "artifact_id sha256 mime size_bytes width height duration_ms fps frame_count",
    )?;
    check(
        c["viewport"]
            == json!({"width":m["width"],"height":m["height"],"device_scale_factor":1,"scroll_x":0,"scroll_y":0})
            && m.get("frame_count") == Some(&Value::Null),
    )?;
    let first = |kind: &str| {
        ordered
            .iter()
            .find(|(_, a)| a["kind"] == kind)
            .map(|(_, a)| *a)
    };
    let primary = first("video")
        .or_else(|| first("screenshot"))
        .ok_or_else(invalid)?;
    check(
        primary["id"] == m["artifact_id"]
            && primary["kind"] == c["kind"]
            && primary["mime"] == m["mime"]
            && primary["sha256"] == m["sha256"]
            && primary["size_bytes"] == m["size_bytes"]
            && c.get("trace_artifact_id") == first("trace").map(|a| &a["id"]),
    )?;
    let mut refs = vec![];
    for a in ["annotated_png", "contact_sheet", "poster", "trace"]
        .into_iter()
        .filter_map(first)
        .chain(
            ordered
                .iter()
                .filter(|(_, a)| a["kind"] == "frame")
                .map(|(_, a)| *a),
        )
    {
        let kind = match text(a, "kind")? {
            "poster" | "frame" => "screenshot",
            s => s,
        };
        refs.push((kind, text(a, "id")?, &a["sha256"]));
    }
    refs.sort_by_key(|(k, id, _)| (*k, *id));
    check(
        refs.into_iter()
            .map(|(kind, id, hash)| json!({"kind":kind,"artifact_id":id,"sha256":hash}))
            .eq(rows(r, "artifacts")?.iter().cloned()),
    )
}

fn timeline(c: &Value, t: &Value, r: &Value) -> ApiResult<()> {
    // V1 uses fixed-width UTC milliseconds. Earlier approved plans overloaded
    // task.legacy_updated_at with the submission and had no separate timeline.
    let created = text(c, "created_at")?;
    let intake = text(r, "created_at")?;
    check(intake >= created)?;
    let Some(times) = c.get("legacy_times") else {
        return check(&r["created_at"] == t.get("legacy_updated_at").unwrap_or(&c["created_at"]));
    };
    check(times.as_object().is_some_and(|o| o.len() == 3))?;
    for key in ["submitted_at", "updated_at", "resolved_at"] {
        let value = times.get(key).ok_or_else(invalid)?;
        if !value.is_null() {
            let time = text(times, key)?;
            check(timestamp(time) && time >= created)?;
        }
    }
    check(
        times["updated_at"] == t["legacy_updated_at"]
            && times["submitted_at"].as_str().unwrap_or(created) == intake
            && times["resolved_at"].as_str().is_none_or(|s| s >= intake),
    )
}

pub(super) fn validate(p: &Value, idx: &Index, mapped: &HashSet<&str>) -> ApiResult<()> {
    let mut sessions = HashMap::new();
    for c in rows(p, "captures")? {
        check(sessions.insert(text(c, "task_id")?, c).is_none())?;
    }
    check(rows(p, "rounds")?.len() == sessions.len())?;
    let mut files = HashMap::<_, Vec<_>>::new();
    for a in rows(p, "artifacts")? {
        let task = linked(idx, a, "task_id", "task")?;
        let id = text(task, "id")?;
        let session = sessions.get(id);
        check(
            a.get("capture_id") == session.map(|c| &c["id"])
                && a.get("round_id") == session.map(|c| &c["round_id"])
                && ["run_id", "design_study_id", "legacy_variant_id"]
                    .iter()
                    .all(|k| a.get(k).is_none()),
        )?;
        let suffix = text(a, "legacy_id")?
            .strip_prefix(&format!("{}:", text(task, "legacy_id")?))
            .ok_or_else(invalid)?;
        match text(a, "kind")? {
            "legacy_review" => check(suffix == "review_md" && a["mime"] == "text/plain")?,
            "legacy_ai_prompt" => check(suffix == "ai_prompt_md" && a["mime"] == "text/plain")?,
            kind => {
                let i = ordinal(suffix.strip_prefix("file:").ok_or_else(invalid)?)?;
                one(
                    a,
                    "mime",
                    match kind {
                        "trace" => "application/json",
                        "video" => "video/mp4 video/webm",
                        "poster" | "frame" | "screenshot" | "annotated_png" | "contact_sheet" => {
                            "image/png image/jpeg image/webp image/gif"
                        }
                        _ => return Err(invalid()),
                    },
                )?;
                files.entry(id).or_default().push((i, a));
            }
        }
    }
    let mut seen = HashSet::new();
    for (id, c) in sessions {
        fields(
            c,
            "id legacy_id dedupe_key project_id schema_version task_id round_id kind source created_at created_by url page_title viewport media annotations trace_artifact_id summary legacy_times",
        )?;
        let t = linked(idx, c, "task_id", "task")?;
        let r = linked(idx, c, "round_id", "round")?;
        fields(
            r,
            "id legacy_id dedupe_key project_id schema_version task_id capture_id kind round_number previous_round_id created_at created_by summary artifacts",
        )?;
        let author = &c["created_by"];
        fields(author, "kind id")?;
        check(
            author == &json!({"kind":"system","id":"legacy-import:redline"})
                || (author["kind"] == "user" && mapped.contains(text(author, "id")?)),
        )?;
        check(
            c["source"] == "extension"
                && c["legacy_id"] == t["legacy_id"]
                && text(c, "created_at")? == t["legacy_created_at"]
                && r["schema_version"] == 1
                && r["kind"] == "intake"
                && r["round_number"] == 1
                && r.get("previous_round_id") == Some(&Value::Null)
                && r["capture_id"] == c["id"]
                && r["task_id"] == id
                && r["legacy_id"] == c["legacy_id"]
                && &r["created_by"] == author
                && r["summary"] == c["summary"],
        )?;
        timeline(c, t, r)?;
        let ordered = files.get_mut(id).ok_or_else(invalid)?;
        ordered.sort_by_key(|(i, _)| *i);
        media(c, r, ordered)?;
        metadata(c, idx, &mut seen)?;
    }
    check(seen.len() == rows(p, "annotations")?.len())
}
