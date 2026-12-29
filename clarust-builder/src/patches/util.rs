use std::fs;
use std::path::{Path};
use std::process::Command;

#[derive(Debug)]
pub enum PatchError {
    Msg(String),
}
impl std::fmt::Display for PatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self { PatchError::Msg(s) => write!(f, "{s}") }
    }
}
impl std::error::Error for PatchError {}
impl From<std::io::Error> for PatchError {
    fn from(e: std::io::Error) -> Self { PatchError::Msg(e.to_string()) }
}

pub fn log(msg: &str) { println!("\x1b[0;32m{}\x1b[0m", msg); }
pub fn read_text(path: &Path) -> Result<String, PatchError> {
    fs::read_to_string(path).map_err(|e| PatchError::Msg(format!("{}: {e}", path.display())))
}
pub fn write_text(path: &Path, content: &str) -> Result<(), PatchError> {
    fs::write(path, content).map_err(|e| PatchError::Msg(format!("{}: {e}", path.display())))
}

pub fn git_apply_check(patch_file: &Path) -> Result<(), PatchError> {
    let status = Command::new("git")
        .args(["apply", "--check"])
        .arg(patch_file)
        .status()
        .map_err(|e| PatchError::Msg(format!("git apply --check: {e}")))?;
    if !status.success() {
        return Err(PatchError::Msg(format!("git apply --check failed for {}", patch_file.display())));
    }
    Ok(())
}
pub fn git_apply(patch_file: &Path) -> Result<(), PatchError> {
    let status = Command::new("git")
        .args(["apply"])
        .arg(patch_file)
        .status()
        .map_err(|e| PatchError::Msg(format!("git apply: {e}")))?;
    if !status.success() {
        return Err(PatchError::Msg(format!("git apply failed for {}", patch_file.display())));
    }
    Ok(())
}

