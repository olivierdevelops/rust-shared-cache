use crate::domain::{CachePolicy, KeyDecision, UncacheableReason};

/// Whether to store this result, and if not, why.
pub struct StoreDecision {
    pub store: bool,
    pub reason: Option<UncacheableReason>,
}

// vhco:usecase cache.decide_cacheability(decision: KeyDecision, elapsed_ms: u64, policy: CachePolicy) -> bool
// vhco:label Decide whether to store a result
// vhco:about Applied after a real compile: was this result worth keeping?
pub fn decide_cacheability(
    decision: &KeyDecision,
    elapsed_ms: u64,
    policy: &CachePolicy,
) -> StoreDecision {
    // vhco:todo honour-decision -- never store a result the classifier already ruled uncacheable
    if !decision.cacheable {
        return StoreDecision {
            store: false,
            reason: decision.reason,
        };
    }

    // vhco:todo respect-read-only -- in read-only mode consume the cache but never write it, so a CI job can share a warmed cache without mutating it
    if policy.read_only {
        return StoreDecision {
            store: false,
            reason: None,
        };
    }

    // vhco:todo threshold-skip -- an invocation that compiled faster than the configured minimum is not stored. The default minimum is 0, so by default nothing is skipped; a user who finds hashing a fast crate costs more than recompiling it can raise it with RUST_CACHE_MIN_COMPILE_MS
    if elapsed_ms < policy.minimum_compile_time_ms {
        return StoreDecision {
            store: false,
            reason: Some(UncacheableReason::BelowThreshold),
        };
    }

    StoreDecision {
        store: true,
        reason: None,
    }
}
