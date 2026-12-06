use crate::domain::{FsCapabilities, Strategy};

// vhco:usecase materialize.choose_strategy(capabilities: FsCapabilities, requested: Strategy) -> Strategy needs FsProbe
// vhco:label Choose a materialization strategy
// vhco:about Picks the cheapest placement the filesystem can actually perform, honouring an explicit request where possible.
pub fn choose_strategy(capabilities: &FsCapabilities, requested: Strategy) -> Strategy {
    // vhco:todo honour-explicit-request -- an explicit choice is usually made to work around a tool that cannot cope with the default, so respect it whenever the filesystem can support it
    match requested {
        Strategy::Hardlink if capabilities.hardlink => return Strategy::Hardlink,
        Strategy::Reflink if capabilities.reflink => return Strategy::Reflink,
        Strategy::Copy => return Strategy::Copy,
        // A request the filesystem cannot satisfy falls through to automatic
        // selection rather than failing: the user asked for cheap placement,
        // not for the build to stop.
        _ => {}
    }

    // vhco:todo prefer-native-clone -- where the platform's copy-on-write clone is native and probed to work (macOS clonefile on APFS), clone before hard-linking: it costs no blocks either, and each checkout gets its own file, so file times never travel between checkouts through a shared inode (INC-2026-0007)
    if capabilities.clonefile && capabilities.reflink {
        return Strategy::Reflink;
    }

    // vhco:todo prefer-hardlink -- a hard link consumes no additional blocks at all, so it is the best answer whenever cache and target share a device
    if capabilities.hardlink && capabilities.same_device {
        return Strategy::Hardlink;
    }

    // vhco:todo then-reflink -- a reflink shares blocks until one side is written, which is nearly as good and works across subvolumes
    if capabilities.reflink {
        return Strategy::Reflink;
    }

    // vhco:todo always-fall-back-to-copy -- materialization must never fail for want of a filesystem feature
    Strategy::Copy
}
