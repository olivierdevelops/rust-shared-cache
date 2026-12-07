mod support;

use rust_shared_cache::domain::{CachePolicy, PolicyOverrides, PolicySource};
use rust_shared_cache::features::cache::resolve_policy;

fn overrides(value: Option<&str>) -> PolicyOverrides {
    PolicyOverrides {
        read_only: false,
        min_compile_ms: value.map(String::from),
        linked_outputs_reproducible: true,
        workspace: false,
    }
}

// vhco:test cache.resolve_policy -- with no override the threshold is the default of 0 and its source is the default
#[test]
fn unset_override_gives_the_default() {
    let resolved = resolve_policy(&overrides(None));
    assert_eq!(resolved.policy, CachePolicy::default());
    assert_eq!(resolved.policy.minimum_compile_time_ms, 0);
    assert_eq!(resolved.threshold_source, PolicySource::Default);
    assert!(resolved.rejected.is_empty());
}

// vhco:test cache.resolve_policy -- a whole number of milliseconds from 0 to 600000 is accepted, including both ends
#[test]
fn valid_overrides_are_applied() {
    for (text, ms) in [("250", 250u64), ("0", 0), ("600000", 600_000), ("007", 7)] {
        let resolved = resolve_policy(&overrides(Some(text)));
        assert_eq!(resolved.policy.minimum_compile_time_ms, ms, "{text}");
        assert_eq!(
            resolved.threshold_source,
            PolicySource::Environment,
            "{text}"
        );
        assert!(resolved.rejected.is_empty(), "{text}");
    }
}

// vhco:test cache.resolve_policy -- anything else is refused, keeps the default, and is recorded with its raw text and a fixed reason; nothing is guessed at
#[test]
fn invalid_overrides_are_rejected_and_reported() {
    for text in [
        "600001",
        "-1",
        "abc",
        "",
        " 250",
        "250 ",
        "2.5",
        "1e3",
        "+5",
        "99999999999999999999999",
    ] {
        let resolved = resolve_policy(&overrides(Some(text)));
        assert_eq!(resolved.policy.minimum_compile_time_ms, 0, "{text:?}");
        assert_eq!(resolved.threshold_source, PolicySource::Default, "{text:?}");
        assert_eq!(resolved.rejected.len(), 1, "{text:?}");
        let rejected = &resolved.rejected[0];
        assert_eq!(rejected.name, "RUST_CACHE_MIN_COMPILE_MS");
        assert_eq!(rejected.value, text);
        assert_eq!(
            rejected.message(),
            format!(
                "ignoring RUST_CACHE_MIN_COMPILE_MS=\"{text}\": expected a whole number of milliseconds from 0 to 600000"
            )
        );
    }
}

// vhco:test cache.resolve_policy -- read-only mode passes through unchanged and independent of the threshold
#[test]
fn read_only_passes_through() {
    let resolved = resolve_policy(&PolicyOverrides {
        read_only: true,
        min_compile_ms: Some("250".into()),
        linked_outputs_reproducible: true,
        workspace: false,
    });
    assert!(resolved.policy.read_only);
    assert_eq!(resolved.policy.minimum_compile_time_ms, 250);
}

// vhco:test cache.resolve_policy -- PROP-2026-0012 R1: own crates are cached only with RUST_CACHE_WORKSPACE; without it the policy is exactly the default
#[test]
fn own_crates_follow_the_workspace_setting() {
    assert!(
        !resolve_policy(&PolicyOverrides::default())
            .policy
            .cache_project_crates
    );
    assert_eq!(
        resolve_policy(&PolicyOverrides::default()).policy,
        CachePolicy::default()
    );
    let on = resolve_policy(&PolicyOverrides {
        workspace: true,
        ..PolicyOverrides::default()
    });
    assert!(on.policy.cache_project_crates);
    assert!(on.policy.cache_dependencies);
}
