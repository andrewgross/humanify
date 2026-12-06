//! Small shared utilities. The concurrency limiter is NOT here: it is a
//! pipeline utility (its consumers are the processor and the sweep), not a
//! CLI one.

use std::path::Path;

/// A Node `fs` error's message (`ENOENT: no such file or directory, open
/// '<path>'`), the headline printed for a failed read.
pub fn node_fs_error(e: &std::io::Error, syscall: &str, path: &str) -> String {
    use std::io::ErrorKind;
    match e.kind() {
        ErrorKind::NotFound => format!("ENOENT: no such file or directory, {syscall} '{path}'"),
        ErrorKind::PermissionDenied => format!("EACCES: permission denied, {syscall} '{path}'"),
        ErrorKind::IsADirectory => "EISDIR: illegal operation on a directory, read".to_string(),
        _ => format!("{e}, {syscall} '{path}'"),
    }
}

/// A failed file operation, printed as [`node_fs_error`] words it.
#[derive(Debug, thiserror::Error)]
#[error("{}", node_fs_error(.source, .syscall, .path))]
pub struct NodeFsError {
    pub source: std::io::Error,
    pub syscall: &'static str,
    pub path: String,
}

/// Crash loudly with a red message on stderr.
pub fn err(message: &str) -> ! {
    eprintln!("\x1b[31m{message}\x1b[0m");
    std::process::exit(1);
}

/// Crash loudly with a red message and an explicit exit code.
pub fn err_with_code(message: &str, code: i32) -> ! {
    eprintln!("\x1b[31m{message}\x1b[0m");
    std::process::exit(code);
}

/// Checks that the input file exists; a missing one is a loud failure.
pub fn ensure_file_exists(filename: &Path) {
    if !filename.exists() {
        err(&format!("File {} not found", filename.display()));
    }
}

/// Escape a string for literal use inside a regex pattern — the single
/// owner of the question. Note: for Rust's `regex` crate the escapes differ
/// (`$` is NOT special in Rust regex patterns outside groups); this uses
/// the ECMA-RegExp semantics because its consumers render patterns for
/// cross-implementation comparison. Consumer crates decide.
pub fn escape_regexp(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        if matches!(
            c,
            '.' | '*' | '+' | '?' | '^' | '$' | '{' | '}' | '(' | ')' | '|' | '[' | ']' | '\\'
        ) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Whole-identifier matching pattern: lookarounds
/// over the identifier charset, because `\b` is wrong for minified names
/// containing `$` (not a regex word character). Returns the PATTERN STRING;
/// regex flags are the consumer engine's concern (JavaScript takes them as
/// `new RegExp(pattern, flags)` — a second argument, not pattern content).
pub fn identifier_regex_pattern(name: &str) -> String {
    let escaped = name.replace('$', "\\$");
    format!("(?<![A-Za-z0-9_$]){escaped}(?![A-Za-z0-9_$])")
}
