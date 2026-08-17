use crate::features::observe::ArtifactLister;
use std::path::Path;

// vhco:infra FsArtifactLister -- answers whether a path Cargo named exists on disk
// vhco:file stat artifact paths reported by cargo
pub struct FsArtifactLister;

impl ArtifactLister for FsArtifactLister {
    fn exists(&self, path: &Path) -> bool {
        path.is_file()
    }
}
