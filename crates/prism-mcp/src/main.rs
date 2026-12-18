#[tokio::main]
async fn main() {
    prism_mcp::init_stderr_tracing();
    let cli = prism_mcp::parse_cli_args(std::env::args());
    if let Err(err) = prism_mcp::run_stdio(cli).await {
        tracing::error!(error = %err, "prism-mcp server exited with fatal error");
        std::process::exit(1);
    }
}
