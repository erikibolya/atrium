//! Disconnect a capture request while its final blob promotion is queued.
mod p2_07_support;
mod p5_02_support;
mod support;

use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use atrium_server::{
    auth::Clock,
    visual::{VisualConfig, install_visual_config},
};
use axum::http::StatusCode;
use p2_07_support::{TestApp, seed_project};
use p5_02_support::*;
use sqlx::PgPool;
use support::db::{migrated_test_db_or_skip, wait_for_lock_wait};
use time::OffsetDateTime;
use tokio::sync::{Notify, oneshot};

#[derive(Debug, Default)]
struct PublicationClock {
    armed: AtomicBool,
    checked: Notify,
}

impl Clock for PublicationClock {
    fn now(&self) -> OffsetDateTime {
        if self.armed.swap(false, Ordering::Relaxed) {
            self.checked.notify_one();
        }
        OffsetDateTime::now_utc()
    }
}

async fn pause_publication(pool: &PgPool, clock: &PublicationClock) -> mpsc::Sender<()> {
    wait_for_lock_wait(
        pool,
        "UPDATE visual_idempotency_keys",
        Some(true),
        "receipt",
    )
    .await;
    // The preview has already been installed. Reserve the sole blocking thread
    // before allowing the request to run its pre-promotion credential check.
    let (release, barrier) = mpsc::channel();
    let (started, ready) = oneshot::channel();
    tokio::task::spawn_blocking(move || {
        started.send(()).unwrap();
        barrier.recv_timeout(Duration::from_secs(60)).unwrap();
    });
    ready.await.unwrap();
    clock.armed.store(true, Ordering::Relaxed);
    release
}

fn screenshot() -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 640, 320);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    writer
        .write_image_data(&[10, 20, 30, 255].repeat(640 * 320))
        .unwrap();
    writer.finish().unwrap();
    bytes
}

async fn metadata(pool: &PgPool, captures: i64) {
    for table in [
        "visual_captures",
        "visual_rounds",
        "visual_round_artifacts",
        "visual_derived_artifacts",
        "visual_idempotency_keys",
    ] {
        assert_eq!(count_rows(pool, table).await, captures, "{table}");
    }
    assert_eq!(count_rows(pool, "artifacts").await, captures * 2);
}

#[test]
fn disconnect_preserves_publication_locks_until_cleanup() {
    tokio::runtime::Builder::new_current_thread()
        .max_blocking_threads(1)
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let Some(db) = migrated_test_db_or_skip("publication").await else {
                return;
            };
            assert!(install_visual_config(VisualConfig::from_lookup(|key| {
                (key == "ATRIUM_VISUAL_PNG_THUMBNAILS").then(|| "1".into())
            })));
            let clock = Arc::new(PublicationClock::default());
            let app = TestApp::with_clock(&db, 1024 * 1024, clock.clone());
            tokio::time::timeout(Duration::from_secs(45), exercise(&app, &clock))
                .await
                .expect("publication or rollback stalled");
            drop(app);
            db.cleanup().await.unwrap();
        });
}

async fn exercise(app: &TestApp, clock: &PublicationClock) {
    let pool = &app.pool;
    let (owner, session) = seed_user_and_login(app, pool, "owner@example.test", "owner").await;
    let project = seed_project(pool, "publication", owner).await;
    let headers = session.mutation_headers();
    let png = screenshot();
    let info = screenshot_metadata(640, 320, vec![]);
    let submit = || {
        upload_capture(
            app,
            project,
            &headers,
            &info,
            Some(&png),
            None,
            Some("publication-retry-01"),
            "screen.png",
            Some("image/png"),
        )
    };
    sqlx::raw_sql(
        "CREATE FUNCTION pause_receipt() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN PERFORM pg_advisory_xact_lock(502, 1); RETURN NEW; END $$;
         CREATE TRIGGER pause_receipt BEFORE UPDATE OF response_status ON visual_idempotency_keys
         FOR EACH ROW EXECUTE FUNCTION pause_receipt()",
    )
    .execute(pool)
    .await
    .unwrap();
    let mut gate = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(502, 1)")
        .execute(&mut *gate)
        .await
        .unwrap();
    // On this single-thread runtime the notification can only be observed
    // once the upload yields at spawn_blocking. Dropping select drops the HTTP future.
    let release = tokio::select! {
        response = submit() => panic!("upload returned early: {}", response.text),
        release = async {
            let release = pause_publication(pool, clock).await;
            gate.rollback().await.unwrap();
            clock.checked.notified().await;
            release
        } => release,
    };
    let blobs = || app.state.artifact_store().scan_stored_blobs().unwrap();
    let staged = || {
        fs::read_dir(app.artifact_root.join(".tmp"))
            .unwrap()
            .count()
    };
    assert_eq!(blobs().len(), 1, "published thumbnail");
    assert_eq!(staged(), 1, "staged source");
    let error = sqlx::query("SELECT id FROM projects WHERE id=$1 FOR UPDATE NOWAIT")
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().code().as_deref(),
        Some("55P03")
    );
    release.send(()).unwrap();
    sqlx::query("SELECT id FROM projects WHERE id=$1 FOR UPDATE")
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(blobs().len(), 0);
    assert_eq!(staged(), 0);
    metadata(pool, 0).await;
    assert_eq!(
        event_texts_for_project(pool, project).await,
        Vec::<String>::new()
    );
    assert_eq!(
        audit_metadata_texts(pool, project).await,
        Vec::<String>::new()
    );

    let retry = submit().await;
    assert_eq!(retry.status, StatusCode::OK, "{}", retry.text);
    assert_eq!(retry.body["capture"]["derivation"]["status"], "ready");
    metadata(pool, 1).await;
    assert_eq!(blobs().len(), 2);
    assert_eq!(staged(), 0);
    assert_ne!(
        event_texts_for_project(pool, project).await,
        Vec::<String>::new()
    );
}
