//! Atrium control-plane server binary entry point.

use atrium_server::{AppState, ServerConfig, build_router, db};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = ServerConfig::from_env()?;
    let log_config = atrium_server::observability::LogStoreConfig::from_env();
    let _ = atrium_server::observability::init_tracing(config.log_filter(), log_config);
    atrium_server::observability::mark_process_started();
    tracing::info!(
        bind = %config.bind_addr(),
        database = %config.redacted_database_url(),
        "starting atrium-server"
    );

    let pool = db::pool::connect(config.database_url()).await?;
    db::migrations::run(&pool).await?;
    tracing::info!("database migrations are current");

    let listener = tokio::net::TcpListener::bind(config.bind_addr()).await?;
    let address = listener.local_addr()?;
    tracing::info!(%address, "atrium-server listening");

    let supervisor_enabled = config.supervisor_enabled();
    let state = AppState::new(pool, config);
    let reaper_task = atrium_server::design::spawn_live_preview_reaper(state.clone());
    let boost_reaper_task = atrium_server::temporary_boosts::spawn_reaper_loop(state.clone());
    let background_task = if supervisor_enabled {
        atrium_server::supervisor::spawn_supervisor_loop(state.clone())
    } else {
        atrium_server::api::recovery::spawn_recovery_loop(state.clone())
    };
    let environment_reconcile_task =
        atrium_server::environments::spawn_reconciliation_loop(state.clone());
    let checkout_sync_reconcile_task =
        atrium_server::updates::spawn_checkout_sync_reconcile_loop(state.clone());
    let serve_result = axum::serve(
        listener,
        build_router(state).into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await;
    if let Some(handle) = background_task {
        handle.abort();
    }
    if let Some(handle) = reaper_task {
        handle.abort();
    }
    if let Some(handle) = boost_reaper_task {
        handle.abort();
    }
    if let Some(handle) = environment_reconcile_task {
        handle.abort();
    }
    if let Some(handle) = checkout_sync_reconcile_task {
        handle.abort();
    }
    serve_result?;

    Ok(())
}

async fn shutdown_signal() {
    match tokio::signal::ctrl_c().await {
        Ok(()) => tracing::info!("shutdown signal received"),
        Err(error) => tracing::warn!(%error, "failed to listen for shutdown signal"),
    }
}
