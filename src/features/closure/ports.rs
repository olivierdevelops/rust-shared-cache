use crate::domain::SourceClosure;

// vhco:port ClosureStore { load(String) -> Option<SourceClosure>; save(SourceClosure) -> bool }
// vhco:about Remembers which files a compilation read, keyed by its fast key. The store is a cache of a prediction, never an authority: losing it costs a recompile, never correctness.
pub trait ClosureStore {
    fn load(&self, fast_key: &str) -> Option<SourceClosure>;
    fn save(&self, closure: &SourceClosure) -> bool;
}

// vhco:port DepInfoReader { read(PathBuf) -> Option<Vec<PathBuf>> }
// vhco:about Reads the source paths out of a rustc `.d` dependency-info file. rustc enumerates the module closure for us, so the wrapper never reimplements `mod` resolution.
pub trait DepInfoReader {
    fn read(&self, dep_info: &std::path::Path) -> Option<Vec<std::path::PathBuf>>;
}
