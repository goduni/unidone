//! HTTP server for Unidone.
use std::{env, error::Error, net::SocketAddr};
use tokio::{net::TcpListener, signal::ctrl_c, sync::watch};
use tracing_subscriber::{EnvFilter, fmt};

type StartupError = Box<dyn Error + Send + Sync>;

fn main() -> Result<(), StartupError> {
    if let Err(error) = dotenvy::from_path(".env")
        && !error.not_found()
    {
        return Err("unable to read or parse .env".into());
    }
    init_tracing();
    serve()
}

fn init_tracing() {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("unidone=info"));
    let use_json =
        env::var("LOG_FORMAT").is_ok_and(|format| format.trim().eq_ignore_ascii_case("json"));
    if use_json {
        fmt().with_env_filter(filter).json().init();
    } else {
        fmt().with_env_filter(filter).init();
    }
}

#[tokio::main]
async fn serve() -> Result<(), StartupError> {
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let api = unidone::api_with_shutdown(&env::var("DATABASE_URL")?, shutdown_rx).await?;
    let address = env::var("BIND_ADDR").unwrap_or_else(|_| String::from("127.0.0.1:3000"));
    let listener = TcpListener::bind(&address).await?;
    tracing::info!(address = %address, "Unidone server listening");
    axum::serve(
        listener,
        api.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal(shutdown_tx))
    .await?;
    tracing::info!("Unidone server stopped cleanly");
    Ok(())
}

async fn shutdown_signal(trigger: watch::Sender<bool>) {
    wait_for_signal().await;
    tracing::info!("shutdown signal received");
    let _ = trigger.send(true);
}

#[cfg(unix)]
async fn wait_for_signal() {
    use tokio::signal::unix::{Signal, SignalKind, signal};
    async fn select_signal(stream: &mut Signal) {
        tokio::select! {
            _ = ctrl_c() => {}
            _ = stream.recv() => {}
        }
    }
    match signal(SignalKind::terminate()) {
        Ok(mut stream) => select_signal(&mut stream).await,
        Err(error) => {
            tracing::warn!(error = %error, "failed to install SIGTERM handler");
            let _ = ctrl_c().await;
        }
    }
}

#[cfg(not(unix))]
async fn wait_for_signal() {
    let _ = ctrl_c().await;
}
