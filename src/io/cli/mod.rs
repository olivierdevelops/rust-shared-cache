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
    /// Remove cache entries to bring the cache under its size and age limits.
    Gc {
        /// Report what would be removed without removing anything.
        #[arg(long)]
        dry_run: bool,
        /// Maximum total cache size, e.g. 20GB. Zero disables the size limit.
        #[arg(long, default_value = "30GB")]
        max_size: String,
        /// Evict entries unused for longer than this many days. Zero disables.
        #[arg(long, default_value_t = 90)]
        older_than_days: i64,
    },
    /// Explain why a crate is stored in more than one variant.
    Why {
        /// Crate name as rustc names it (`-` is read as `_`).
        #[arg(value_name = "CRATE")]
        crate_name: String,
        /// Print the report as JSON.
        #[arg(long)]
        json: bool,
        /// Maximum number of variants printed (the reference is always first).
        #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u32).range(1..=1000))]
        limit: u32,
    },
    /// Rank crates by the bytes their extra variants hold, root causes first. Changes nothing.
    Align {
        /// Print the report as JSON.
        #[arg(long)]
        json: bool,
        /// Only crates with at least this many variants.
        #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u32).range(2..=1000))]
        min_variants: u32,
    },
}

pub use report_render::{
    human_bytes, parse_size, render_align, render_doctor, render_gc, render_machine_summary,
    render_report, render_scrub, render_why,
};
