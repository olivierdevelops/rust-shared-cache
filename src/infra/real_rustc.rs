use std::path::Path;
use std::process::Command;

// vhco:infra RealRustc -- executes the compiler the wrapper stands in front of
// vhco:arg forward every rustc argument unchanged
// vhco:about stdout, stderr and the exit code are forwarded exactly, because Cargo parses all three. Any alteration breaks the build.
pub struct RealRustc;

impl RealRustc {
    pub fn run(&self, rustc: &Path, args: &[String]) -> std::io::Result<i32> {
        let status = Command::new(rustc).args(args).status()?;
        Ok(status.code().unwrap_or(-1))
    }
}
