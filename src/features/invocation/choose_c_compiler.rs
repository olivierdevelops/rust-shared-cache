use crate::domain::is_own_program;

// vhco:usecase invocation.choose_c_compiler(value: Option<String>, is_program: bool, default: String) -> Vec<String>
// vhco:label Choose the compiler a stand-in runs
// vhco:about Turns the user's `CC` or `CXX` into the command `rust-cache-cc` or `rust-cache-cxx` runs: a program and its leading arguments, never empty (PROP-2026-0022 API-01).
// vhco:example value="gcc -m32" => ["gcc","-m32"]
pub fn choose_c_compiler(value: Option<&str>, is_program: bool, default: &str) -> Vec<String> {
    // vhco:todo users-compiler-first -- CC (or CXX) as the user set it is the compiler to run, split at whitespace as the cc crate does unless the whole value is an existing file; unset or blank means the default
    // vhco:todo never-run-itself -- a package such as jemalloc passes the stand-in on as CC; leading words that name this tool's programs are dropped, so a stand-in can never start itself
    let value = value.unwrap_or_default().trim();
    // vhco:step split -- an existing file is one word, anything else is split at whitespace
    let words: Vec<String> = if is_program {
        vec![value.to_string()]
    } else {
        value.split_whitespace().map(String::from).collect()
    };
    // vhco:step drop-own -- leading words naming this tool's programs => dropped
    let command: Vec<String> = words
        .into_iter()
        .skip_while(|word| is_own_program(word))
        .collect();
    // vhco:step default -- nothing left => the default compiler
    if command.is_empty() {
        vec![default.to_string()]
    } else {
        command
    }
}
