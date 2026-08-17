pub mod report_render;

use clap::{Parser, Subcommand};

/// `cargo shared-cache …` — at v0.1 the tool only observes; it never modifies a build.
#[derive(Parser, Debug)]
#[command(
    name = "cargo-shared-cache",
    version,
    about = "Global shared build cache for Cargo (v0.1: artifact observer)"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Run a real cargo build, then report how much artifact content is duplicated.
    Observe {
        /// Project directory to observe.
        #[arg(long, default_value = ".")]
        path: String,
        /// Extra arguments forwarded to `cargo build` (e.g. --release).
        #[arg(last = true)]
        cargo_args: Vec<String>,
    },
    /// Show duplication aggregated across every project observed on this machine.
    Stats,
    /// Report the observer's environment and store health.
    Doctor,
}

pub use report_render::{human_bytes, render_machine_summary, render_report};
