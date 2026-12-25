//! P3-05 pure knowledge rule tests: lifecycle matrix, caps/multibyte bounds, citations,
//! secrets, stable keys, curator allowlist and active-slice selection.

#![allow(clippy::too_many_lines)]

use atrium_core::knowledge::{
    CANONICAL_ROLE_KEYS, CURATOR_GUIDELINES, CURATOR_STABLE_KEYS, CitationKind, DocumentStatus,
    KnowledgeCaps, KnowledgeCitation, KnowledgeDocumentDraft, KnowledgeDocumentSnapshot,
    KnowledgeError, KnowledgeScope, TransitionActor, authorize_transition, build_active_slice,
    contains_secret, curator_guideline, default_guideline_draft, default_guideline_drafts,
    is_canonical_role_key, is_canonical_uuid_v7, is_curator_stable_key, is_valid_citation_url,
    is_valid_stable_key, truncate_utf8_bytes, validate_curator_draft, validate_curator_provenance,
    validate_curator_target, validate_decision_note, validate_document_fields,
    validate_proposal_draft,
};
use atrium_core::prompt::KnowledgeScope as PromptKnowledgeScope;
use atrium_core::redaction::{REDACTED, RedactionConfig};

const PROJECT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";
const PROJECT2_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01";
const TASK_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03";
const RUN_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e04";
const ARTIFACT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e15";
const SECRET_PAT: &str = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";
const SECRET_BEARER: &str = "Bearer TEST_SecretBearerValue";

fn draft(scope: KnowledgeScope) -> KnowledgeDocumentDraft {
    KnowledgeDocumentDraft {
        stable_key: None,
        scope,
        role_key: match scope {
            KnowledgeScope::Project => None,
            KnowledgeScope::Role => Some("programmer".to_owned()),
        },
        title: "Guideline".to_owned(),
        summary: Some("Short summary".to_owned()),
        body: "Always run the tests before finishing.".to_owned(),
        citations: vec![KnowledgeCitation {
            kind: CitationKind::Project,
            reference: PROJECT_ID.to_owned(),
            label: Some("Project".to_owned()),
        }],
    }
}

fn snapshot(
    id: &str,
    project_id: &str,
    scope: KnowledgeScope,
    role_key: Option<&str>,
    status: DocumentStatus,
    title: &str,
    body: &str,
) -> KnowledgeDocumentSnapshot {
    KnowledgeDocumentSnapshot {
        document_id: id.to_owned(),
        project_id: project_id.to_owned(),
        team_id: None,
        stable_key: None,
        scope,
        role_key: role_key.map(str::to_owned),
        status,
        title: title.to_owned(),
        summary: None,
        body: body.to_owned(),
        citations: vec![KnowledgeCitation {
            kind: CitationKind::Task,
            reference: TASK_ID.to_owned(),
            label: Some("Task".to_owned()),
        }],
        revision: 1,
    }
}

fn assert_secret_error(errors: &[KnowledgeError], secret: &str) {
    assert!(
        errors.iter().any(KnowledgeError::is_secret),
        "expected a secret error, got {errors:?}"
    );
    for error in errors {
        assert!(!error.message().contains(secret));
        assert!(!error.path().contains(secret));
        assert_eq!(error.code() == "secret_detected", error.is_secret());
    }
}

#[test]
fn curator_allowlist_covers_project_and_five_role_guidelines() {
    assert_eq!(CURATOR_STABLE_KEYS.len(), 6);
    assert_eq!(CURATOR_GUIDELINES.len(), 6);
    assert_eq!(
        CURATOR_STABLE_KEYS,
        [
            "project-guidelines",
            "role-guidelines-programmer",
            "role-guidelines-reviewer",
            "role-guidelines-orchestrator",
            "role-guidelines-qa",
            "role-guidelines-designer"
        ]
    );
    for guideline in CURATOR_GUIDELINES {
        assert!(is_curator_stable_key(guideline.stable_key));
        assert!(is_valid_stable_key(guideline.stable_key));
        let found = curator_guideline(guideline.stable_key).expect("allowlisted guideline");
        assert_eq!(found.scope, guideline.scope);
        assert_eq!(found.role_key, guideline.role_key);
        validate_curator_target(guideline.stable_key, guideline.scope, guideline.role_key)
            .expect("matching curator target");
    }
    let project = curator_guideline("project-guidelines").expect("project guideline");
    assert_eq!(project.scope, KnowledgeScope::Project);
    assert_eq!(project.role_key, None);
    for guideline in CURATOR_GUIDELINES
        .iter()
        .filter(|guideline| guideline.role_key.is_some())
    {
        let role = guideline.role_key.expect("role guideline key");
        assert!(CANONICAL_ROLE_KEYS.contains(&role));
        let key = format!("role-guidelines-{role}");
        let found = curator_guideline(&key).expect("role guideline");
        assert_eq!(found.scope, KnowledgeScope::Role);
        assert_eq!(found.role_key, Some(role));
    }
    assert!(CANONICAL_ROLE_KEYS.contains(&"qa"));
    assert!(CANONICAL_ROLE_KEYS.contains(&"designer"));
    assert!(!is_curator_stable_key("custom-guidelines"));
    assert!(!is_curator_stable_key("role-guidelines-tester"));
    assert!(validate_curator_target("custom-guidelines", KnowledgeScope::Project, None).is_err());
    assert!(matches!(
        validate_curator_target(
            "project-guidelines",
            KnowledgeScope::Role,
            Some("programmer")
        ),
        Err(KnowledgeError::CuratorScopeMismatch)
    ));
    assert!(matches!(
        validate_curator_target(
            "role-guidelines-programmer",
            KnowledgeScope::Role,
            Some("reviewer")
        ),
        Err(KnowledgeError::CuratorScopeMismatch)
    ));
}

#[test]
fn default_guideline_drafts_are_valid_substantive_and_cover_qa() {
    let caps = KnowledgeCaps::default();
    let drafts = default_guideline_drafts();
    assert_eq!(drafts.len(), CURATOR_GUIDELINES.len());
    assert_eq!(
        drafts
            .iter()
            .filter_map(|draft| draft.stable_key.as_deref())
            .collect::<Vec<_>>(),
        CURATOR_STABLE_KEYS.to_vec()
    );
    for draft in &drafts {
        let validated = validate_curator_draft(draft, &caps).expect("valid default guideline");
        assert!(
            validated.body.len() > 500,
            "default guideline must be substantive"
        );
        assert!(validated.body.contains("AGENTS.md"));
        assert!(
            draft
                .summary
                .as_deref()
                .is_some_and(|summary| summary.len() > 40)
        );
    }
    let qa = default_guideline_draft("role-guidelines-qa").expect("qa guideline draft");
    assert_eq!(qa.scope, KnowledgeScope::Role);
    assert_eq!(qa.role_key.as_deref(), Some("qa"));
    assert!(qa.body.contains("acceptance criteria"));
    let designer =
        default_guideline_draft("role-guidelines-designer").expect("designer guideline draft");
    assert_eq!(designer.scope, KnowledgeScope::Role);
    assert_eq!(designer.role_key.as_deref(), Some("designer"));
    assert!(designer.body.contains("Design Studio"));
    assert!(designer.body.contains("human-only"));
    assert!(designer.body.contains("packages/tokens"));
}

#[test]
fn lifecycle_transition_matrix_never_allows_proposer_activation() {
    let statuses = [
        DocumentStatus::Proposed,
        DocumentStatus::Active,
        DocumentStatus::Superseded,
        DocumentStatus::Rejected,
    ];
    for from in statuses {
        for to in statuses {
            for actor in [
                TransitionActor::Proposer,
                TransitionActor::HumanApprover,
                TransitionActor::TrustedCurator,
            ] {
                let result =
                    authorize_transition(actor, from, to, None, KnowledgeScope::Project, None);
                if actor == TransitionActor::Proposer {
                    assert!(
                        matches!(result, Err(KnowledgeError::TransitionNotAllowed { .. })),
                        "proposer must never transition documents"
                    );
                } else if actor == TransitionActor::TrustedCurator {
                    assert!(matches!(result, Err(KnowledgeError::CuratorKeyNotAllowed)));
                } else {
                    let expected_human = matches!(
                        (from, to),
                        (
                            DocumentStatus::Proposed,
                            DocumentStatus::Active | DocumentStatus::Rejected
                        ) | (DocumentStatus::Active, DocumentStatus::Superseded)
                    );
                    assert_eq!(result.is_ok(), expected_human, "{from} -> {to}");
                    if !expected_human {
                        assert!(matches!(
                            result,
                            Err(KnowledgeError::TransitionNotAllowed { .. })
                        ));
                    }
                }
            }
        }
    }

    // Human approver: Proposed -> Active and Proposed -> Rejected; Active -> Superseded.
    assert!(
        authorize_transition(
            TransitionActor::HumanApprover,
            DocumentStatus::Proposed,
            DocumentStatus::Active,
            Some("custom-guideline"),
            KnowledgeScope::Project,
            None,
        )
        .is_ok()
    );
    assert!(
        authorize_transition(
            TransitionActor::HumanApprover,
            DocumentStatus::Proposed,
            DocumentStatus::Rejected,
            Some("custom-guideline"),
            KnowledgeScope::Project,
            None,
        )
        .is_ok()
    );
    assert_eq!(
        authorize_transition(
            TransitionActor::HumanApprover,
            DocumentStatus::Active,
            DocumentStatus::Active,
            None,
            KnowledgeScope::Project,
            None,
        ),
        Err(KnowledgeError::TransitionNotAllowed {
            from: DocumentStatus::Active,
            to: DocumentStatus::Active,
            actor: TransitionActor::HumanApprover,
        })
    );
    for terminal in [DocumentStatus::Superseded, DocumentStatus::Rejected] {
        for to in statuses {
            assert!(
                authorize_transition(
                    TransitionActor::HumanApprover,
                    terminal,
                    to,
                    None,
                    KnowledgeScope::Project,
                    None,
                )
                .is_err()
            );
        }
    }

    // Trusted curator: only one of the allowlisted keys, correct scope/role, and only
    // activate/supersede - never reject a general proposal.
    assert!(
        authorize_transition(
            TransitionActor::TrustedCurator,
            DocumentStatus::Proposed,
            DocumentStatus::Active,
            Some("role-guidelines-programmer"),
            KnowledgeScope::Role,
            Some("programmer"),
        )
        .is_ok()
    );
    assert!(
        authorize_transition(
            TransitionActor::TrustedCurator,
            DocumentStatus::Active,
            DocumentStatus::Superseded,
            Some("project-guidelines"),
            KnowledgeScope::Project,
            None,
        )
        .is_ok()
    );
    assert!(matches!(
        authorize_transition(
            TransitionActor::TrustedCurator,
            DocumentStatus::Proposed,
            DocumentStatus::Active,
            Some("arbitrary-key"),
            KnowledgeScope::Project,
            None,
        ),
        Err(KnowledgeError::CuratorKeyNotAllowed)
    ));
    assert!(matches!(
        authorize_transition(
            TransitionActor::TrustedCurator,
            DocumentStatus::Proposed,
            DocumentStatus::Active,
            Some("role-guidelines-reviewer"),
            KnowledgeScope::Role,
            Some("programmer"),
        ),
        Err(KnowledgeError::CuratorScopeMismatch)
    ));
    assert!(matches!(
        authorize_transition(
            TransitionActor::TrustedCurator,
            DocumentStatus::Proposed,
            DocumentStatus::Rejected,
            Some("project-guidelines"),
            KnowledgeScope::Project,
            None,
        ),
        Err(KnowledgeError::TransitionNotAllowed { .. })
    ));

    // Proposer path can never transition anything, including Proposed -> Active.
    for to in statuses {
        assert!(matches!(
            authorize_transition(
                TransitionActor::Proposer,
                DocumentStatus::Proposed,
                to,
                Some("project-guidelines"),
                KnowledgeScope::Project,
                None,
            ),
            Err(KnowledgeError::TransitionNotAllowed { .. })
        ));
    }
}

#[test]
fn validation_normalizes_content_citations_hash_and_bytes() {
    let mut input = draft(KnowledgeScope::Role);
    input.summary = Some("  Summary with ěščř  ".to_owned());
    input.body = "  Body with ěščř and more.  ".to_owned();
    input.citations = vec![
        KnowledgeCitation {
            kind: CitationKind::Url,
            reference: "https://docs.example.test/guide/one".to_owned(),
            label: Some("  Docs  ".to_owned()),
        },
        KnowledgeCitation {
            kind: CitationKind::Run,
            reference: RUN_ID.to_owned(),
            label: None,
        },
        KnowledgeCitation {
            kind: CitationKind::Artifact,
            reference: ARTIFACT_ID.to_owned(),
            label: Some("Artifact".to_owned()),
        },
        KnowledgeCitation {
            kind: CitationKind::Task,
            reference: TASK_ID.to_owned(),
            label: Some("Task".to_owned()),
        },
        KnowledgeCitation {
            kind: CitationKind::Project,
            reference: PROJECT_ID.to_owned(),
            label: Some("Project".to_owned()),
        },
    ];
    let caps = KnowledgeCaps::default();
    let validated = validate_document_fields(&input, &caps).expect("valid draft");
    assert_eq!(validated.title, "Guideline");
    assert_eq!(validated.summary.as_deref(), Some("Summary with ěščř"));
    assert_eq!(validated.body, "Body with ěščř and more.");
    assert_eq!(validated.scope, KnowledgeScope::Role);
    assert_eq!(validated.role_key.as_deref(), Some("programmer"));
    assert_eq!(validated.citations[0].kind, CitationKind::Project);
    assert_eq!(validated.citations[1].kind, CitationKind::Task);
    assert_eq!(validated.citations[2].kind, CitationKind::Run);
    assert_eq!(validated.citations[3].kind, CitationKind::Artifact);
    assert_eq!(validated.citations[4].kind, CitationKind::Url);
    assert_eq!(validated.citations[4].label.as_deref(), Some("Docs"));
    assert_eq!(
        validated.content_bytes,
        u64::try_from(
            validated.title.len()
                + validated.summary.as_ref().map_or(0, String::len)
                + validated.body.len()
        )
        .expect("bytes")
    );
    assert!(validated.content_hash.starts_with("sha256:"));
    assert_eq!(validated.content_hash.len(), 71);

    let mut reordered = input.clone();
    reordered.citations.reverse();
    let second = validate_document_fields(&reordered, &caps).expect("valid draft");
    assert_eq!(
        validated, second,
        "citation input order must not change output"
    );
}

#[test]
fn validation_enforces_caps_with_multibyte_utf8_bytes() {
    let caps = KnowledgeCaps::default();

    let mut empty_title = draft(KnowledgeScope::Project);
    empty_title.title = "   ".to_owned();
    let errors = validate_document_fields(&empty_title, &caps).expect_err("empty title");
    assert!(errors.contains(&KnowledgeError::EmptyTitle));

    let mut empty_body = draft(KnowledgeScope::Project);
    empty_body.body = "\n\t ".to_owned();
    let errors = validate_document_fields(&empty_body, &caps).expect_err("empty body");
    assert!(errors.contains(&KnowledgeError::EmptyBody));

    let mut long_title = draft(KnowledgeScope::Project);
    long_title.title = "x".repeat(201);
    let errors = validate_document_fields(&long_title, &caps).expect_err("long title");
    assert!(errors.contains(&KnowledgeError::TitleTooLong { max_bytes: 200 }));

    let mut long_summary = draft(KnowledgeScope::Project);
    long_summary.summary = Some("y".repeat(1025));
    let errors = validate_document_fields(&long_summary, &caps).expect_err("long summary");
    assert!(errors.contains(&KnowledgeError::SummaryTooLong { max_bytes: 1024 }));

    let mut long_body = draft(KnowledgeScope::Project);
    long_body.body = "z".repeat(8193);
    let errors = validate_document_fields(&long_body, &caps).expect_err("long body");
    assert!(errors.contains(&KnowledgeError::BodyTooLong { max_bytes: 8192 }));

    // Multibyte UTF-8: 4096 * 2-byte chars = 8192 bytes exactly, accepted.
    let mut multibyte = draft(KnowledgeScope::Project);
    multibyte.body = "ě".repeat(4096);
    multibyte.title = "ě".repeat(100); // 200 bytes exactly
    let validated = validate_document_fields(&multibyte, &caps).expect("exact multibyte caps");
    assert_eq!(validated.body.len(), 8192);
    assert_eq!(validated.title.len(), 200);

    // One extra multibyte character (8194 bytes) is rejected.
    let mut over = draft(KnowledgeScope::Project);
    over.body = "ě".repeat(4097);
    let errors = validate_document_fields(&over, &caps).expect_err("over multibyte caps");
    assert!(errors.contains(&KnowledgeError::BodyTooLong { max_bytes: 8192 }));

    // Custom tight caps.
    let tight = KnowledgeCaps::new()
        .with_max_title_bytes(8)
        .with_max_summary_bytes(8)
        .with_max_body_bytes(8)
        .with_max_document_bytes(12);
    let mut small = draft(KnowledgeScope::Project);
    small.title = "12345678".to_owned();
    small.summary = None;
    small.body = "12345678".to_owned();
    let errors = validate_document_fields(&small, &tight).expect_err("document cap");
    assert!(errors.contains(&KnowledgeError::DocumentTooLong { max_bytes: 12 }));

    // UTF-8 truncation never splits a character and never exceeds the byte cap.
    for cap in 0..=12 {
        let (bounded, truncated) = truncate_utf8_bytes("ěščřžý", cap, "…[truncated]");
        assert!(bounded.len() <= cap, "cap {cap} produced {}", bounded.len());
        assert!(bounded.is_char_boundary(bounded.len()));
        assert_eq!(truncated, cap < "ěščřžý".len());
    }
    let (bounded, truncated) = truncate_utf8_bytes("ěščřžýáíé", 6, "…");
    assert!(truncated);
    assert!(bounded.len() <= 6);
    assert!(bounded.ends_with('…'));
}

#[test]
fn stable_keys_and_role_scope_rules_are_strict() {
    assert!(is_valid_stable_key("project-guidelines"));
    assert!(is_valid_stable_key("code-style-2"));
    assert!(is_valid_stable_key("a"));
    let too_long = "a".repeat(65);
    for invalid in [
        "",
        "Upper",
        "-leading",
        "trailing-",
        "double--hyphen",
        "white space",
        "under_score",
        "slash/key",
        too_long.as_str(),
    ] {
        assert!(
            !is_valid_stable_key(invalid),
            "{invalid:?} should be invalid"
        );
    }

    for role in CANONICAL_ROLE_KEYS {
        assert!(is_canonical_role_key(role));
    }
    assert!(!is_canonical_role_key("tester"));
    assert!(!is_canonical_role_key("Programmer"));

    let caps = KnowledgeCaps::default();

    let mut project_with_role = draft(KnowledgeScope::Project);
    project_with_role.role_key = Some("programmer".to_owned());
    let errors = validate_document_fields(&project_with_role, &caps).expect_err("role key");
    assert!(errors.contains(&KnowledgeError::ProjectScopeRoleKeyNotAllowed));

    let mut role_without_key = draft(KnowledgeScope::Role);
    role_without_key.role_key = None;
    let errors = validate_document_fields(&role_without_key, &caps).expect_err("missing role");
    assert!(errors.contains(&KnowledgeError::MissingRoleKey));

    let mut role_unknown = draft(KnowledgeScope::Role);
    role_unknown.role_key = Some("tester".to_owned());
    let errors = validate_document_fields(&role_unknown, &caps).expect_err("unknown role");
    assert!(errors.contains(&KnowledgeError::UnknownRoleKey));

    let mut bad_key = draft(KnowledgeScope::Project);
    bad_key.stable_key = Some("Bad Key".to_owned());
    let errors = validate_document_fields(&bad_key, &caps).expect_err("bad stable key");
    assert!(errors.contains(&KnowledgeError::InvalidStableKey));

    let mut general_key = draft(KnowledgeScope::Project);
    general_key.stable_key = Some("code-style".to_owned());
    let validated = validate_proposal_draft(&general_key, &caps).expect("general key allowed");
    assert_eq!(validated.stable_key.as_deref(), Some("code-style"));

    for reserved in CURATOR_STABLE_KEYS {
        let mut proposal = draft(KnowledgeScope::Project);
        proposal.stable_key = Some(reserved.to_owned());
        let errors =
            validate_proposal_draft(&proposal, &caps).expect_err("curator key is reserved");
        assert!(
            errors.contains(&KnowledgeError::ReservedCuratorKey),
            "reserved key {reserved} must be rejected for general proposals"
        );
    }
}

#[test]
fn citation_validation_bounds_ordering_and_secret_scanning() {
    assert!(is_canonical_uuid_v7(PROJECT_ID));
    assert!(is_canonical_uuid_v7(TASK_ID));
    assert!(!is_canonical_uuid_v7(
        "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00"
            .to_uppercase()
            .as_str()
    ));
    assert!(!is_canonical_uuid_v7("not-a-uuid"));
    assert!(!is_canonical_uuid_v7(
        "0193b7a2-5c1e-4f30-9a44-2b8f1c6d9e00"
    ));

    assert!(is_valid_citation_url("https://docs.example.test/guide/one"));
    assert!(is_valid_citation_url("https://example.test:8443/a-b_c.d~e"));
    for invalid in [
        "http://docs.example.test/guide",
        "https://user:pass@example.test/guide",
        "https://example.test/guide?token=TEST_X",
        "https://example.test/guide#frag",
        "https://example.test/../escape",
        "https:///missing-host",
        "javascript:alert(1)",
        "https://example.test/white space",
    ] {
        assert!(!is_valid_citation_url(invalid), "{invalid:?}");
    }

    let caps = KnowledgeCaps::default();

    let mut invalid_refs = draft(KnowledgeScope::Project);
    invalid_refs.citations = vec![
        KnowledgeCitation {
            kind: CitationKind::Project,
            reference: "not-a-uuid".to_owned(),
            label: None,
        },
        KnowledgeCitation {
            kind: CitationKind::Url,
            reference: "http://insecure.example.test".to_owned(),
            label: None,
        },
        KnowledgeCitation {
            kind: CitationKind::Artifact,
            reference: ARTIFACT_ID.to_owned(),
            label: None,
        },
    ];
    let errors = validate_document_fields(&invalid_refs, &caps).expect_err("invalid refs");
    assert!(errors.contains(&KnowledgeError::InvalidCitationReference { index: 0 }));
    assert!(errors.contains(&KnowledgeError::InvalidCitationReference { index: 1 }));

    let mut duplicate = draft(KnowledgeScope::Project);
    duplicate.citations = vec![
        KnowledgeCitation {
            kind: CitationKind::Task,
            reference: TASK_ID.to_owned(),
            label: None,
        },
        KnowledgeCitation {
            kind: CitationKind::Task,
            reference: TASK_ID.to_owned(),
            label: None,
        },
    ];
    let errors = validate_document_fields(&duplicate, &caps).expect_err("duplicate citation");
    assert!(errors.contains(&KnowledgeError::DuplicateCitation { index: 1 }));

    let mut too_many = draft(KnowledgeScope::Project);
    too_many.citations = (0..17)
        .map(|_| KnowledgeCitation {
            kind: CitationKind::Task,
            reference: TASK_ID.to_owned(),
            label: None,
        })
        .collect();
    let errors = validate_document_fields(&too_many, &caps).expect_err("too many");
    assert!(errors.contains(&KnowledgeError::TooManyCitations { max: 16 }));

    let mut long_label = draft(KnowledgeScope::Project);
    long_label.citations = vec![KnowledgeCitation {
        kind: CitationKind::Task,
        reference: TASK_ID.to_owned(),
        label: Some("l".repeat(257)),
    }];
    let errors = validate_document_fields(&long_label, &caps).expect_err("label cap");
    assert!(
        errors
            .iter()
            .any(|error| matches!(error, KnowledgeError::CitationLabelTooLong { index: 0, .. }))
    );

    let mut secret_citation = draft(KnowledgeScope::Project);
    secret_citation.citations = vec![KnowledgeCitation {
        kind: CitationKind::Url,
        reference: format!("https://example.test/{SECRET_PAT}"),
        label: Some(SECRET_PAT.to_owned()),
    }];
    let errors = validate_document_fields(&secret_citation, &caps).expect_err("secret citation");
    assert_secret_error(&errors, SECRET_PAT);
    assert!(
        errors
            .iter()
            .any(|error| error.path() == "/citations/0/reference")
    );
    assert!(
        errors
            .iter()
            .any(|error| error.path() == "/citations/0/label")
    );
}

#[test]
fn secret_sentinels_are_rejected_without_echoing_values() {
    let caps = KnowledgeCaps::default();

    let mut title = draft(KnowledgeScope::Project);
    title.title = format!("Token {SECRET_PAT}");
    let errors = validate_document_fields(&title, &caps).expect_err("secret title");
    assert_secret_error(&errors, SECRET_PAT);
    assert!(errors.iter().any(|error| error.path() == "/title"));

    let mut summary = draft(KnowledgeScope::Project);
    summary.summary = Some(format!("Authorization: {SECRET_BEARER}"));
    let errors = validate_document_fields(&summary, &caps).expect_err("secret summary");
    assert_secret_error(&errors, "TEST_SecretBearerValue");
    assert!(errors.iter().any(|error| error.path() == "/summary"));

    let mut body = draft(KnowledgeScope::Project);
    body.body = "Set password=TEST_PasswordValue in the env.".to_owned();
    let errors = validate_document_fields(&body, &caps).expect_err("secret body");
    assert_secret_error(&errors, "TEST_PasswordValue");
    assert!(errors.iter().any(|error| error.path() == "/body"));

    let mut database_url = draft(KnowledgeScope::Project);
    database_url.body = "postgres://atrium:TEST_DbPassword@db.internal:5432/atrium".to_owned();
    let errors = validate_document_fields(&database_url, &caps).expect_err("db url");
    assert_secret_error(&errors, "TEST_DbPassword");

    let ok = draft(KnowledgeScope::Project);
    assert!(!contains_secret(&ok.body));
    assert!(validate_document_fields(&ok, &caps).is_ok());
}

#[test]
fn decision_notes_and_curator_provenance_are_bounded_and_scanned() {
    assert_eq!(validate_decision_note(None).expect("none"), None);
    assert_eq!(validate_decision_note(Some("  ")).expect("blank"), None);
    assert_eq!(
        validate_decision_note(Some("  not relevant  ")).expect("note"),
        Some("not relevant".to_owned())
    );
    assert!(matches!(
        validate_decision_note(Some(&"n".repeat(1001))),
        Err(KnowledgeError::DecisionNoteTooLong { max_bytes: 1000 })
    ));
    let secret = validate_decision_note(Some(&format!("leaked {SECRET_PAT}"))).expect_err("secret");
    assert!(secret.is_secret());
    assert!(!secret.message().contains(SECRET_PAT));

    assert!(validate_curator_provenance("orchestrator", "auto-curator").is_ok());
    assert!(validate_curator_provenance("system:curator", "orchestrator.loop.v1").is_ok());
    for (actor, source) in [
        ("", "auto-curator"),
        ("orchestrator", ""),
        ("Orchestrator", "auto-curator"),
        ("orchestrator", "has space"),
        ("orchestrator", SECRET_PAT),
    ] {
        assert!(matches!(
            validate_curator_provenance(actor, source),
            Err(KnowledgeError::InvalidProvenance)
        ));
    }
}

#[test]
fn curator_draft_validation_allows_only_the_allowlisted_guidelines() {
    let caps = KnowledgeCaps::default();
    for guideline in CURATOR_GUIDELINES {
        let mut input = draft(guideline.scope);
        input.stable_key = Some(guideline.stable_key.to_owned());
        input.role_key = guideline.role_key.map(str::to_owned);
        input.title = guideline.title.to_owned();
        let validated = validate_curator_draft(&input, &caps).expect("allowlisted draft");
        assert_eq!(validated.stable_key.as_deref(), Some(guideline.stable_key));
    }

    let mut arbitrary = draft(KnowledgeScope::Project);
    arbitrary.stable_key = Some("arbitrary-key".to_owned());
    let errors = validate_curator_draft(&arbitrary, &caps).expect_err("arbitrary key");
    assert!(errors.contains(&KnowledgeError::CuratorKeyNotAllowed));

    let mut missing = draft(KnowledgeScope::Project);
    missing.stable_key = None;
    let errors = validate_curator_draft(&missing, &caps).expect_err("missing key");
    assert!(errors.contains(&KnowledgeError::CuratorKeyNotAllowed));

    let mut mismatch = draft(KnowledgeScope::Role);
    mismatch.stable_key = Some("project-guidelines".to_owned());
    mismatch.role_key = Some("programmer".to_owned());
    let errors = validate_curator_draft(&mismatch, &caps).expect_err("scope mismatch");
    assert!(errors.contains(&KnowledgeError::CuratorScopeMismatch));

    let mut secret = draft(KnowledgeScope::Project);
    secret.stable_key = Some("project-guidelines".to_owned());
    secret.body = format!("never store {SECRET_PAT}");
    let errors = validate_curator_draft(&secret, &caps).expect_err("secret");
    assert_secret_error(&errors, SECRET_PAT);

    let mut oversized = draft(KnowledgeScope::Project);
    oversized.stable_key = Some("project-guidelines".to_owned());
    oversized.body = "x".repeat(9000);
    let errors = validate_curator_draft(&oversized, &caps).expect_err("oversized");
    assert!(
        errors
            .iter()
            .any(|error| matches!(error, KnowledgeError::BodyTooLong { max_bytes: 8192 }))
    );
}

#[test]
fn active_slice_selects_only_active_same_project_role_matches_deterministically() {
    let mut docs = vec![
        snapshot(
            "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
            PROJECT_ID,
            KnowledgeScope::Project,
            None,
            DocumentStatus::Active,
            "Project guidelines",
            "Project body",
        ),
        snapshot(
            "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e21",
            PROJECT_ID,
            KnowledgeScope::Role,
            Some("programmer"),
            DocumentStatus::Active,
            "Programmer guidelines",
            "Programmer body",
        ),
        snapshot(
            "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e22",
            PROJECT_ID,
            KnowledgeScope::Role,
            Some("reviewer"),
            DocumentStatus::Active,
            "Reviewer guidelines",
            "Reviewer body",
        ),
        snapshot(
            "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e23",
            PROJECT_ID,
            KnowledgeScope::Project,
            None,
            DocumentStatus::Proposed,
            "Proposed knowledge",
            "Must never appear",
        ),
        snapshot(
            "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e24",
            PROJECT_ID,
            KnowledgeScope::Project,
            None,
            DocumentStatus::Rejected,
            "Rejected knowledge",
            "Must never appear",
        ),
        snapshot(
            "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e25",
            PROJECT_ID,
            KnowledgeScope::Project,
            None,
            DocumentStatus::Superseded,
            "Superseded knowledge",
            "Must never appear",
        ),
        snapshot(
            "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e26",
            PROJECT2_ID,
            KnowledgeScope::Project,
            None,
            DocumentStatus::Active,
            "Other project",
            "Must never appear",
        ),
    ];
    let caps = KnowledgeCaps::default();
    let redaction = RedactionConfig::default();
    let slice = build_active_slice(&docs, PROJECT_ID, Some("programmer"), &caps, &redaction);
    let ids: Vec<&str> = slice
        .documents
        .iter()
        .map(|doc| doc.document_id.as_str())
        .collect();
    // Role-scoped entries sort before project entries (matching prompt renderer ordering).
    assert_eq!(
        ids,
        [
            "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e21",
            "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20"
        ]
    );
    assert_eq!(slice.documents[0].scope, KnowledgeScope::Role);
    assert_eq!(slice.documents[0].role_key.as_deref(), Some("programmer"));
    assert_eq!(slice.documents[1].scope, KnowledgeScope::Project);
    assert_eq!(slice.documents[0].citations.len(), 1);
    assert_eq!(slice.documents[0].citations[0].reference, TASK_ID);
    assert!(!slice.truncated);
    let serialized = format!("{slice:?}");
    for absent in [
        "Proposed knowledge",
        "Rejected knowledge",
        "Superseded knowledge",
        "Other project",
        "Reviewer body",
    ] {
        assert!(!serialized.contains(absent), "{absent} leaked into slice");
    }

    // Project-only slice when no role is supplied.
    let project_only = build_active_slice(&docs, PROJECT_ID, None, &caps, &redaction);
    assert_eq!(project_only.documents.len(), 1);
    assert_eq!(
        project_only.documents[0].document_id,
        "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20"
    );

    // Input ordering does not affect output.
    docs.reverse();
    let reversed = build_active_slice(&docs, PROJECT_ID, Some("programmer"), &caps, &redaction);
    assert_eq!(slice, reversed);

    // Prompt entries conversion preserves scope mapping and includes summary.
    let mut with_summary = slice.clone();
    with_summary.documents[0].summary = Some("Role summary".to_owned());
    let entries = with_summary.to_prompt_entries();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].scope, PromptKnowledgeScope::Role);
    assert_eq!(entries[0].role_key.as_deref(), Some("programmer"));
    assert_eq!(entries[0].body, "Role summary\n\nProgrammer body");
    assert_eq!(entries[1].scope, PromptKnowledgeScope::Project);
    assert_eq!(entries[1].role_key, None);
    assert_eq!(
        slice.total_bytes,
        slice
            .documents
            .iter()
            .map(|doc| doc.content_bytes)
            .sum::<u64>()
    );
}

#[test]
fn active_slice_redacts_bounds_truncates_and_never_leaks_secrets() {
    let long_body = "ě".repeat(1500); // 3000 bytes
    let mut docs = vec![
        snapshot(
            "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30",
            PROJECT_ID,
            KnowledgeScope::Role,
            Some("programmer"),
            DocumentStatus::Active,
            &format!("Title {SECRET_PAT}"),
            &format!("Body {SECRET_BEARER}\n{long_body}"),
        ),
        snapshot(
            "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e31",
            PROJECT_ID,
            KnowledgeScope::Project,
            None,
            DocumentStatus::Active,
            "Second",
            "Second body content",
        ),
    ];
    docs[0].citations[0].label = Some(format!("Label {SECRET_PAT}"));

    let caps = KnowledgeCaps::new()
        .with_max_slice_entry_bytes(512)
        .with_max_slice_total_bytes(700)
        .with_max_slice_documents(2);
    let redaction = RedactionConfig::default();
    let slice = build_active_slice(&docs, PROJECT_ID, Some("programmer"), &caps, &redaction);
    assert!(slice.truncated, "oversized slice must report truncation");
    assert!(slice.total_bytes <= 700);
    for doc in &slice.documents {
        assert!(doc.body.len() <= 512);
        assert!(doc.content_bytes <= 700);
    }
    assert!(slice.documents[0].title.contains(REDACTED));
    assert!(slice.documents[0].body.contains(REDACTED));
    assert!(
        slice.documents[0]
            .body
            .is_char_boundary(slice.documents[0].body.len())
    );
    let serialized = format!("{slice:?}");
    assert!(!serialized.contains(SECRET_PAT));
    assert!(!serialized.contains("TEST_SecretBearerValue"));

    let one_doc_caps = KnowledgeCaps::new()
        .with_max_slice_entry_bytes(512)
        .with_max_slice_total_bytes(100);
    let tight = build_active_slice(
        &docs,
        PROJECT_ID,
        Some("programmer"),
        &one_doc_caps,
        &redaction,
    );
    assert!(tight.truncated);
    assert!(tight.total_bytes <= 100);
    for doc in &tight.documents {
        assert!(doc.body.len() <= 512);
        assert!(doc.content_bytes <= 100);
    }

    let zero = KnowledgeCaps::new()
        .with_max_slice_total_bytes(0)
        .with_max_slice_entry_bytes(0);
    let empty = build_active_slice(&docs, PROJECT_ID, Some("programmer"), &zero, &redaction);
    assert_eq!(empty.documents.len(), 0);
    assert!(empty.truncated);
    assert_eq!(empty.total_bytes, 0);
}
