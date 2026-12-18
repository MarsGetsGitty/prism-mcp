pub mod error_map;
pub mod server;
pub mod tools;

use std::path::PathBuf;
use std::sync::Arc;

use prism_core::paths::{resolve_default_data_dir, resolve_prism_exe};
use rmcp::ServiceExt;
use tracing_subscriber::EnvFilter;

use crate::server::{PrismMcpServer, ServerRuntimeConfig};

#[derive(Debug, Clone, Default)]
pub struct CliArgs {
    pub prism_dir: Option<PathBuf>,
    pub prism_exe: Option<PathBuf>,
    pub allow_live_writes: bool,
}

pub fn parse_cli_args(args: impl IntoIterator<Item = String>) -> CliArgs {
    let mut parsed = CliArgs {
        allow_live_writes: env_flag_truthy("PRISM_MCP_ALLOW_LIVE"),
        ..CliArgs::default()
    };
    let mut iter = args.into_iter().skip(1);
    while let Some(arg) = iter.next() {
        if arg == "--prism-dir" {
            if let Some(val) = iter.next() {
                parsed.prism_dir = Some(PathBuf::from(val));
            }
        } else if let Some(val) = arg.strip_prefix("--prism-dir=") {
            parsed.prism_dir = Some(PathBuf::from(val));
        } else if arg == "--prism-exe" {
            if let Some(val) = iter.next() {
                parsed.prism_exe = Some(PathBuf::from(val));
            }
        } else if let Some(val) = arg.strip_prefix("--prism-exe=") {
            parsed.prism_exe = Some(PathBuf::from(val));
        } else if arg == "--allow-live-writes" {
            parsed.allow_live_writes = true;
        }
    }
    parsed
}

fn env_flag_truthy(name: &str) -> bool {
    std::env::var(name).is_ok_and(|val| {
        let v = val.trim();
        v == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("yes")
    })
}

pub fn init_stderr_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    if tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .try_init()
        .is_err()
    {
        tracing::debug!("tracing subscriber already initialized");
    }
}

pub async fn run_stdio(cli: CliArgs) -> Result<(), Box<dyn std::error::Error>> {
    let default_data_dir = resolve_default_data_dir(cli.prism_dir.as_deref())
        .ok()
        .map(|d| d.path().to_path_buf());
    let prism_exe = resolve_prism_exe(cli.prism_exe.as_deref());

    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        default_data_dir = ?default_data_dir,
        prism_exe = ?prism_exe,
        allow_live_writes = cli.allow_live_writes,
        "starting prism-mcp stdio server"
    );

    let cfg = Arc::new(ServerRuntimeConfig {
        default_data_dir,
        prism_exe,
        allow_live_writes: cli.allow_live_writes,
    });
    let server = PrismMcpServer::new(cfg);
    let service = server.serve(rmcp::transport::io::stdio()).await?;
    let _ = service.waiting().await?;
    Ok(())
}
