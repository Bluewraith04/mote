//! Runs the installed standalone `mote-lsp` language server over stdio.

use std::path::{Path, PathBuf};
use std::process::Command;

use mote_packages::{default_home, shown};

use crate::cli::{Outcome, Parsed};

fn lsp_binary_name() -> String {
    format!("mote-lsp{}", std::env::consts::EXE_SUFFIX)
}

/// Locates `mote-lsp` via `MOTE_LSP`, `<home>/bin/`, beside `mote`, or on `PATH`.
pub fn resolve_lsp_bin(home: Option<&Path>, current_exe: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(explicit) = std::env::var_os("MOTE_LSP").filter(|v| !v.is_empty()) {
        let path = PathBuf::from(&explicit);
        if path.is_file() {
            return Ok(path);
        }
        return Err(format!("mote-lsp not found in `MOTE_LSP` ({})", shown(&path)));
    }
    let name = lsp_binary_name();
    let resolved_home = home.map(Path::to_path_buf).or_else(default_home);
    if let Some(ref dir) = resolved_home {
        let candidate = dir.join("bin").join(&name);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    if let Some(exe_dir) = current_exe.and_then(|p| p.parent()) {
        let candidate = exe_dir.join(&name);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    if let Some(path_env) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_env) {
            let candidate = dir.join(&name);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    let expected = resolved_home
        .map(|h| shown(&h.join("bin").join(&name)))
        .unwrap_or(name);
    Err(format!("no mote-lsp executable found at {expected} or on PATH; run install.sh / install.ps1"))
}

/// Spawns `mote-lsp` inheriting stdio and returns its exit code.
pub fn run_lsp(parsed: &Parsed, _cwd: &Path) -> Outcome {
    let exe = std::env::current_exe().ok();
    let bin = match resolve_lsp_bin(parsed.home.as_deref(), exe.as_deref()) {
        Ok(path) => path,
        Err(message) => return Outcome::failed(format!("error: {message}\n")),
    };
    match Command::new(&bin).status() {
        Ok(status) => Outcome {
            stdout: String::new(),
            stderr: String::new(),
            code: status.code().unwrap_or(1),
        },
        Err(error) => Outcome::failed(format!("error: cannot run {}: {error}\n", shown(&bin))),
    }
}

#[cfg(test)]
mod tests {
    use mote_packages::testing::Scratch;

    use super::*;

    #[test]
    fn lsp_resolve_finds_binary_in_home_bin_and_errors_when_missing() {
        if std::env::var_os("MOTE_LSP").is_some_and(|v| !v.is_empty()) {
            return;
        }
        let scratch = Scratch::new();
        let home = scratch.path("home");
        let missing = resolve_lsp_bin(Some(&home), None);
        // Only assert failure if not already installed on PATH in host env.
        if std::env::var_os("PATH").is_none_or(|p| {
            !std::env::split_paths(&p).any(|d| d.join(lsp_binary_name()).is_file())
        }) {
            let err = missing.unwrap_err();
            assert!(err.contains("no mote-lsp executable found"), "{err}");
        }
        let bin_name = lsp_binary_name();
        scratch.write(&format!("home/bin/{bin_name}"), "");
        let found = resolve_lsp_bin(Some(&home), None).unwrap();
        assert_eq!(found, home.join("bin").join(bin_name));
    }
}
