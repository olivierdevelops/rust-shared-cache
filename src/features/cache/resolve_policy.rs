use crate::domain::{
    CachePolicy, PolicyOverrides, PolicyResolution, PolicySource, RejectedOverride,
};

const THRESHOLD_VARIABLE: &str = "RUST_CACHE_MIN_COMPILE_MS";
const THRESHOLD_REASON: &str = "expected a whole number of milliseconds from 0 to 600000";

// vhco:usecase cache.resolve_policy(overrides: PolicyOverrides) -> PolicyResolution
// vhco:label Resolve the effective cache policy
// vhco:about Builds the cache policy from its defaults and the overrides the environment supplied. An override that cannot be used is reported, never fatal: a typo in a tuning variable must not stop a build.
pub fn resolve_policy(overrides: &PolicyOverrides) -> PolicyResolution {
    // vhco:todo linked-outputs-per-platform -- linked outputs are cached only where the platform reproduces them byte for byte; on macOS the debug map records object-file paths and times, so a cached proc-macro or binary would differ from a fresh compile (TEST-2026-0019 F-2)
    let mut policy = CachePolicy {
        read_only: overrides.read_only,
        cache_linked_outputs: overrides.linked_outputs_reproducible,
        // vhco:todo own-crates-opt-in -- own crates are cached only when the user asked for it with RUST_CACHE_WORKSPACE; without it nothing changes (PROP-2026-0012 R1)
        cache_project_crates: overrides.workspace,
        ..CachePolicy::default()
    };
    let mut threshold_source = PolicySource::Default;
    let mut rejected = Vec::new();

    if let Some(raw) = &overrides.min_compile_ms {
        // vhco:todo parse-threshold -- accept only ASCII digits within 0 to 600000, so " 250", "-1", "2.5", "" and "1e3" are all refused rather than guessed at
        // vhco:todo reject-invalid -- an unusable value keeps the default and is recorded with its raw text and a fixed reason, so the user is told what was ignored and why, and the build proceeds
        let acceptable = !raw.is_empty() && raw.bytes().all(|byte| byte.is_ascii_digit());
        match raw.parse::<u64>() {
            Ok(ms) if acceptable && ms <= CachePolicy::MAX_MINIMUM_COMPILE_MS => {
                policy.minimum_compile_time_ms = ms;
                threshold_source = PolicySource::Environment;
            }
            _ => rejected.push(RejectedOverride {
                name: THRESHOLD_VARIABLE.to_string(),
                value: raw.clone(),
                reason: THRESHOLD_REASON.to_string(),
            }),
        }
    }

    PolicyResolution {
        policy,
        threshold_source,
        rejected,
    }
}
