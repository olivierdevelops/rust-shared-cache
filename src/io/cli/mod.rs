pub mod report_render;

use clap::{Parser, Subcommand};

/// `cargo shared-cache …`: set up, inspect and maintain the shared build cache.
#[derive(Parser, Debug)]
#[command(
    name = "cargo-shared-cache",
    version,
    about = "A shared build cache for Cargo: compile each dependency once per machine"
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
        #[arg(long, conflicts_with = "auto")]
        dry_run: bool,
        /// Maximum total cache size, e.g. 20GB. Zero disables the size limit.
        /// Default: RUST_CACHE_MAX_SIZE, else 30GB.
        #[arg(long)]
        max_size: Option<String>,
        /// Evict entries, and delete closure records, unused for longer than this
        /// many days. Zero disables. Default: RUST_CACHE_MAX_AGE_DAYS, else 90.
        #[arg(long)]
        older_than_days: Option<i64>,
        /// Run as the automatic background gc: one at a time, report written to
        /// <cache>/gc/last-run.log instead of the terminal.
        #[arg(long)]
        auto: bool,
    },
    /// Remove superseded build outputs, old incremental data and old test scratch from target directories.
    ///
    /// In each Cargo target directory: units that a newer unit of the same package and kind replaced
    /// and that no build used for N days, older incremental directories, and target/tmp entries
    /// unchanged for N days. The newest unit of everything stays. Without PATH, every target
    /// directory the wrapper has served.
    Trim {
        /// Target directories, or project directories whose target/ is one.
        #[arg(value_name = "PATH")]
        paths: Vec<String>,
        /// Days unused before something is removed (2-3650). Default: RUST_CACHE_TRIM_AFTER_DAYS, else 2.
        #[arg(long)]
        older_than_days: Option<i64>,
        /// Print what would be removed without removing anything.
        #[arg(long)]
        dry_run: bool,
        /// Print the report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Turn the cache on for every project: set build.rustc-wrapper in the user Cargo config.
    Enable {
        /// Replace a build.rustc-wrapper that names another program.
        #[arg(long)]
        force: bool,
        /// Also cache the C and C++ that build scripts compile: route it to this tool in [env].
        #[arg(long)]
        c: bool,
    },
    /// Turn the cache off: remove this tool's settings from the user Cargo config.
    Disable {
        /// Remove only the C routing; Rust crates stay cached.
        #[arg(long)]
        c: bool,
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
    human_bytes, insert_line_after, parse_size, render_access_times, render_align, render_c_routed,
    render_c_unrouted, render_closure_deletion, render_disable, render_doctor, render_enable,
    render_gc, render_machine_summary, render_report, render_reuse_summary, render_scrub,
    render_trim, render_trim_status, render_why, trim_target_report,
};
