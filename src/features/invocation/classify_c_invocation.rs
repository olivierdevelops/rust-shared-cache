use crate::domain::{ParsedCCompile, UncacheableReason};

/// Flags whose value is the next argument (or joined, `-Idir`).
const WITH_VALUE: &[&str] = &[
    "-o",
    "-I",
    "-isystem",
    "-iquote",
    "-idirafter",
    "-D",
    "-U",
    "-x",
    "-target",
    "-arch",
    "-isysroot",
];

/// Include-directory flags, in the order the compiler searches them does not matter here: the
/// compiler reports its own order (`-E -v`).
const INCLUDE_FLAGS: &[&str] = &["-I", "-isystem", "-iquote", "-idirafter"];

/// `-f` options that write a second output, load code, or record the command line (which would
/// hold the wrapper's own `-MF` scratch path) — never cached.
const DENIED_F: &[&str] = &[
    "-fprofile",
    "-fdump",
    "-fplugin",
    "-fsave-optimization-record",
    "-fstack-usage",
    "-fcallgraph-info",
    "-ftest-coverage",
    "-fcoverage",
    "-fmodule",
    "-fpch",
    "-fauto-profile",
    "-frecord",
    "-fsyntax-only",
    "-fopt-info",
];

const C_SOURCES: &[&str] = &[".c"];
const CXX_SOURCES: &[&str] = &[".cc", ".cpp", ".cxx", ".c++", ".C"];

// vhco:usecase invocation.classify_c_invocation(args: Vec<String>) -> Result<ParsedCCompile,UncacheableReason>
// vhco:label Classify a C or C++ compile
// vhco:about Decides whether a compile a build script ran through the wrapper is one plain compile the cache may serve: `-c`, exactly one C or C++ source, one `-o`, and every flag on an allowlist built from the corpus's compiles (TEST-2026-0024). Anything else is passed to the compiler untouched (PROP-2026-0020 R2).
// vhco:example args=["-O2","-fPIC","-c","src/a.c","-o","/t/out/x-a.o"] => "Ok(ParsedCCompile)"
pub fn classify_c_invocation(args: &[String]) -> Result<ParsedCCompile, UncacheableReason> {
    // vhco:step Without -c the call links, preprocesses or probes: nothing else about it matters.
    if !args.iter().any(|arg| arg == "-c") {
        return Err(UncacheableReason::CLink);
    }
    let mut parsed = ParsedCCompile::default();
    let mut compile_only = false;
    let mut outputs = Vec::new();
    let mut sources = Vec::new();
    let mut language = None;
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        // vhco:step The value of a separate-value flag is the next argument; a missing value is not a compile we understand.
        let separate = WITH_VALUE.contains(&arg);
        let value = if separate {
            match args.get(index + 1) {
                Some(value) => Some(value.as_str()),
                None => return Err(UncacheableReason::CUnknownFlag),
            }
        } else {
            None
        };
        // vhco:todo refuse-not-a-compile -- -E, -S, -fsyntax-only, a response file and anything without -c produce no single object: c-link
        if matches!(arg, "-E" | "-S") {
            return Err(UncacheableReason::CLink);
        }
        // vhco:todo refuse-own-dependency-file -- -M, -MM, -MD, -MMD, -MP, -MG, -MF, -MT, -MQ: the compile writes its own dependency file, which the cache would not restore (R12): c-dependency-file
        if arg.starts_with("-M") {
            return Err(UncacheableReason::CDependencyFile);
        }
        if arg == "-c" {
            compile_only = true;
        } else if arg == "-o" || (arg.starts_with("-o") && arg.len() > 2) {
            // vhco:step The output is taken out of the keyed arguments: the same compile writes to another path in another target directory.
            outputs.push(value.unwrap_or(&arg[2..]).to_string());
            index += if separate { 2 } else { 1 };
            continue;
        } else if let Some(flag) = INCLUDE_FLAGS
            .iter()
            .find(|flag| arg == **flag || (arg.starts_with(**flag) && arg.len() > flag.len()))
        {
            let dir = value.unwrap_or(&arg[flag.len()..]);
            parsed.include_dirs.push(dir.to_string());
            parsed.search_args.push(arg.to_string());
            if let Some(value) = value {
                parsed.search_args.push(value.to_string());
            }
        } else if arg == "-x" || (arg.starts_with("-x") && arg.len() > 2) {
            // vhco:todo c-or-cxx-only -- -x names the language; only c and c++ are cached (R2)
            let lang = value.unwrap_or(&arg[2..]);
            if !matches!(lang, "c" | "c++") {
                return Err(UncacheableReason::CUnknownFlag);
            }
            language = Some(lang.to_string());
            parsed.search_args.push(arg.to_string());
            if let Some(value) = value {
                parsed.search_args.push(value.to_string());
            }
        } else if !arg.starts_with('-') && !arg.starts_with('@') {
            // vhco:todo one-source -- exactly one C or C++ source; another input (an object, an assembler file) is not a plain compile
            let is_c = C_SOURCES.iter().any(|ext| arg.ends_with(ext));
            let is_cxx = CXX_SOURCES.iter().any(|ext| arg.ends_with(ext));
            if !is_c && !is_cxx {
                return Err(UncacheableReason::CUnknownFlag);
            }
            sources.push((arg.to_string(), if is_c { "c" } else { "c++" }));
        } else {
            // vhco:todo allowlist -- every other flag must be on the allowlist: -O*, -g* (not -gsplit-dwarf or -grecord-gcc-switches), -W* (not -Wl, -Wa, -Wp), -f* (not the denied list), -m*, -D, -U, -std=, -ansi, -pedantic*, -w, -pipe, -pthread, -nostdinc*, -stdlib=, --sysroot=, -isysroot, --target=, -target, -arch; anything else is c-unknown-flag
            match allowed(arg) {
                Allowed::No => return Err(UncacheableReason::CUnknownFlag),
                Allowed::Search => {
                    parsed.search_args.push(arg.to_string());
                    if let Some(value) = value {
                        parsed.search_args.push(value.to_string());
                    }
                }
                Allowed::Yes => {}
            }
        }
        parsed.keyed_args.push(arg.to_string());
        if let Some(value) = value {
            parsed.keyed_args.push(value.to_string());
        }
        index += if separate { 2 } else { 1 };
    }

    if !compile_only {
        return Err(UncacheableReason::CLink);
    }
    // vhco:error c-multiple-sources -- no source or more than one => UncacheableReason::CMultipleSources returns
    if sources.len() != 1 {
        return Err(UncacheableReason::CMultipleSources);
    }
    // vhco:error c-link -- no -o or more than one => UncacheableReason::CLink returns
    if outputs.len() != 1 {
        return Err(UncacheableReason::CLink);
    }
    let (source, by_extension) = sources.remove(0);
    parsed.source = source;
    parsed.output = outputs.remove(0);
    parsed.language = language.unwrap_or_else(|| by_extension.to_string());
    Ok(parsed)
}

enum Allowed {
    Yes,
    /// Allowed, and it changes where headers are found or which are predefined.
    Search,
    No,
}

fn allowed(arg: &str) -> Allowed {
    const EXACT: &[&str] = &[
        "-ansi", "-w", "-pipe", "-pthread", "-fPIC", "-fpic", "-fPIE", "-fpie",
    ];
    const SEARCH_EXACT: &[&str] = &["-nostdinc", "-nostdinc++", "-target", "-arch", "-isysroot"];
    if EXACT.contains(&arg) {
        return Allowed::Yes;
    }
    if SEARCH_EXACT.contains(&arg)
        || arg.starts_with("-stdlib=")
        || arg.starts_with("--sysroot=")
        || arg.starts_with("--target=")
    {
        return Allowed::Search;
    }
    if arg.starts_with("-O") || arg.starts_with("-std=") || arg.starts_with("-pedantic") {
        return Allowed::Yes;
    }
    if (arg.starts_with("-D") || arg.starts_with("-U")) && arg.len() > 2 {
        return Allowed::Yes;
    }
    if matches!(arg, "-D" | "-U") {
        return Allowed::Yes;
    }
    if arg.starts_with("-g") {
        return if arg == "-gsplit-dwarf" || arg.starts_with("-grecord") {
            Allowed::No
        } else {
            Allowed::Yes
        };
    }
    if arg.starts_with("-W") {
        return if arg.starts_with("-Wl,") || arg.starts_with("-Wa,") || arg.starts_with("-Wp,") {
            Allowed::No
        } else {
            Allowed::Yes
        };
    }
    if arg.starts_with("-f") {
        return if DENIED_F.iter().any(|denied| arg.starts_with(denied)) {
            Allowed::No
        } else {
            Allowed::Yes
        };
    }
    // -m options choose the target variant, and with it the multilib include directories.
    if arg.starts_with("-m") && arg.len() > 2 {
        return Allowed::Search;
    }
    Allowed::No
}
