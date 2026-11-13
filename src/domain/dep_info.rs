// vhco:domain DepInfoError { error: String }
// vhco:about Why a dep-info file could not be rendered for a restored hit. It carries no payload: the paths and environment values involved stay out of any message, and every member means the same thing to the wrapper — decline the restore and compile for real.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepInfoError {
    /// A list is empty, or a path cannot be written in the dep-info grammar
    /// that rustc and Cargo share.
    InvalidPath,
    /// A variable name or value cannot be represented, or one name was read
    /// with two different values.
    InvalidEnvironment,
}
