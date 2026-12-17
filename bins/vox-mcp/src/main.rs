//! Run the vox MCP server: `vox-mcp --resource https://vox.directory/mcp --issuer
//! https://vox.directory [--directory http://127.0.0.1:7700] [--bundles https://vox.directory] [--listen 127.0.0.1:7710]
//! [--allow-origin <origin>]...`, with its secret in `VOX_MCP_SECRET` (never on the command
//! line, where other users of the machine could read it).
//!
//! The directory must list the resource URL among its APIs (`--oauth-resource` or
//! `VOX_OAUTH_RESOURCES`) and the secret's SHA-256 for it (`--oauth-introspect` or
//! `VOX_OAUTH_INTROSPECT`). Each flag can also come from the environment: `VOX_MCP_RESOURCE`,
//! `VOX_MCP_ISSUER`, `VOX_MCP_DIRECTORY`, `VOX_MCP_BUNDLES`, `VOX_MCP_LISTEN`, `VOX_MCP_ORIGINS` (space-separated).

use vox_mcp::{Config, Mcp};

fn refuse(why: &str) -> ! {
    tracing::error!("{why}");
    eprintln!("vox-mcp: {why}");
    std::process::exit(2)
}

#[tokio::main]
async fn main() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).with_target(false).with_writer(std::io::stderr).try_init();
    let args: Vec<String> = std::env::args().collect();
    let arg = |k: &str, env: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1).cloned()).or_else(|| std::env::var(env).ok().filter(|v| !v.is_empty()));
    let mut origins: Vec<String> = args.windows(2).filter(|w| w[0] == "--allow-origin").map(|w| w[1].clone()).collect();
    if let Ok(more) = std::env::var("VOX_MCP_ORIGINS") {
        origins.extend(more.split_whitespace().map(String::from));
    }
    let resource = arg("--resource", "VOX_MCP_RESOURCE").unwrap_or_else(|| refuse("name this server's resource URL: --resource or VOX_MCP_RESOURCE"));
    let issuer = arg("--issuer", "VOX_MCP_ISSUER").unwrap_or_else(|| refuse("name the directory's issuer: --issuer or VOX_MCP_ISSUER"));
    let directory = arg("--directory", "VOX_MCP_DIRECTORY").unwrap_or_else(|| issuer.clone());
    let bundles = arg("--bundles", "VOX_MCP_BUNDLES").unwrap_or_else(|| issuer.clone());
    let secret = std::env::var("VOX_MCP_SECRET").unwrap_or_else(|_| refuse("set VOX_MCP_SECRET, the secret whose SHA-256 the directory lists for this resource"));
    let listen = arg("--listen", "VOX_MCP_LISTEN").unwrap_or_else(|| "127.0.0.1:7710".into());
    let mcp = Mcp::new(Config { resource: resource.clone(), issuer, directory, bundles, secret, origins }).unwrap_or_else(|e| refuse(&e));
    let listener = tokio::net::TcpListener::bind(&listen).await.unwrap_or_else(|e| refuse(&format!("can't listen on {listen}: {e}")));
    tracing::info!("vox-mcp listening on {listen} for {resource}");
    if let Err(e) = axum::serve(listener, mcp.router()).await {
        refuse(&format!("the server stopped: {e}"));
    }
}
