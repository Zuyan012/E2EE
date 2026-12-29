//! `clip-relay`: relay untuk dipasang di hosting. Semua pengaturannya dari variabel lingkungan.

use std::io::IsTerminal;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clip_relay::{Config, Relay, SqliteStore};
use tracing_subscriber::EnvFilter;

const HELP: &str = "\
clip-relay: relay untuk clip-sync

Variabel lingkungan:
  CLIP_INSTALL_TOKEN  wajib, minimal 16 karakter; dipakai sekali oleh `clip init`
  CLIP_HOST           nama host relay ini menurut klien, misalnya relay.example
                      (bawaan: 127.0.0.1:PORT, untuk mencoba di komputer sendiri)
  CLIP_ORIGIN         alamat PWA, misalnya https://clip.example
  CLIP_DATA_DIR       folder data (bawaan: ./clip-relay-data)
  CLIP_LISTEN         alamat yang didengarkan (bawaan: 127.0.0.1)
  PORT                port (bawaan: 8787)
  RUST_LOG            tingkat log (bawaan: info)
";

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn run() -> Result<(), String> {
    let token = env("CLIP_INSTALL_TOKEN").filter(|t| t.len() >= 16);
    let token = token.ok_or("CLIP_INSTALL_TOKEN harus diisi, minimal 16 karakter")?;
    let data_dir = PathBuf::from(env("CLIP_DATA_DIR").unwrap_or_else(|| "clip-relay-data".into()));
    let port: u16 = env("PORT").unwrap_or_else(|| "8787".into()).parse().map_err(|_| "PORT harus berupa angka")?;
    let listen = env("CLIP_LISTEN").unwrap_or_else(|| "127.0.0.1".into());

    std::fs::create_dir_all(&data_dir).map_err(|e| format!("folder data tidak bisa dibuat: {e}"))?;
    let store =
        SqliteStore::open(&data_dir.join("relay.db")).map_err(|e| format!("basis data gagal dibuka: {}", e.0))?;
    let mut config = Config::new(token, data_dir);
    config.allowed_origin = env("CLIP_ORIGIN");

    let listener = TcpListener::bind((listen.as_str(), port)).map_err(|e| format!("tidak bisa mendengarkan: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    config.host = env("CLIP_HOST").unwrap_or_else(|| format!("127.0.0.1:{}", addr.port()));
    tracing::info!("mendengarkan di {addr} sebagai {}", config.host);

    let relay = Relay::new(config, Box::new(store)).map_err(|e| format!("relay gagal disiapkan: {e}"))?;
    let runtime = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let result = runtime.block_on(relay.serve(listener, stop_signal()));
    runtime.shutdown_timeout(Duration::from_secs(1));
    result.map_err(|e| e.to_string())
}

/// Ctrl-C di terminal, atau SIGTERM dari hosting.
async fn stop_signal() {
    let ctrl_c = async { tokio::signal::ctrl_c().await.ok() };
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! { _ = ctrl_c => {}, _ = term.recv() => {} }
            return;
        }
    }
    ctrl_c.await;
}

fn main() -> ExitCode {
    if std::env::args().nth(1).is_some() {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    }
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let color = std::io::stderr().is_terminal();
    tracing_subscriber::fmt().with_env_filter(filter).with_ansi(color).with_writer(std::io::stderr).init();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("clip-relay: {e}\n\n{HELP}");
            ExitCode::FAILURE
        }
    }
}
