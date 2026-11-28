use crate::domain::{DisableDecision, WRAPPER_FILE_NAME};
use std::path::Path;

// vhco:usecase setup.plan_disable(current: Option<String>) -> DisableDecision
// vhco:label Decide what disable does
// vhco:about Decides what `cargo shared-cache disable` does: nothing when no wrapper is configured, remove the key only when it names this tool's wrapper, and refuse to touch any other program's setting (PROP-2026-0009 C-02).
// vhco:example current=null => "NotEnabled"
pub fn plan_disable(current: Option<&str>) -> DisableDecision {
    // vhco:todo remove-only-own-value -- disable removes the key only when it names this tool's wrapper; any other value is someone else's setting and is left unchanged with an error
    // vhco:step absent -- nothing configured => NotEnabled
    let Some(value) = current else {
        return DisableDecision::NotEnabled;
    };
    // vhco:step ours -- the file name is this tool's wrapper => Remove
    if Path::new(value)
        .file_name()
        .is_some_and(|name| name == WRAPPER_FILE_NAME)
    {
        return DisableDecision::Remove;
    }
    // vhco:error foreign-wrapper -- another program is configured => DisableDecision::Foreign returns
    DisableDecision::Foreign {
        value: value.to_string(),
    }
}
