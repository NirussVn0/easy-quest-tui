#![forbid(unsafe_code)]
//! Easy Quest TUI — native Rust terminal dashboard for Discord Quest farming.
//!
//! A full port of the TypeScript/Ink implementation, preserving all core
//! features (multi-account farming, anti-detect, proxies, timeouts, in-TUI
//! account management) while fixing quest ordering and stuck-state issues.

mod types;
mod app;
mod config;
mod core;
mod discord;
mod tui;
mod utils;

use anyhow::Result;

#[tokio::main]
async fn main() -> Result<()> {
    // rustls is compiled with BOTH the `ring` and `aws-lc-rs` providers
    // (reqwest/tokio-rustls enable one, tokio-tungstenite the other), so
    // rustls cannot auto-select one at runtime. Install `aws-lc-rs` (the
    // recommended provider) explicitly.
    let _ = tokio_rustls::rustls::crypto::aws_lc_rs::default_provider().install_default();

    // Configuration errors must be shown before the TUI starts (a bare TUI
    // would otherwise swallow the error message).
    let cfg = match config::read_config() {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };

    let mut app = app::App::new(cfg)?;
    app.run().await
}
