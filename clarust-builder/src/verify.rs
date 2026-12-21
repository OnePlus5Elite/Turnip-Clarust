//! Post-build checks for the Clarust package.
//!
//! These checks keep the WinScaler fix in place: the loader-facing library must
//! be the real Turnip, and the Rust ICD shim may only be an extra file.

use std::fs;
use std::path::Path;
use std::process::Command;

/// (archive suffix, pretty name, loader-facing library) for a build variant.
pub fn package_identity(variant: &str) -> Result<(&'static str, &'static str, &'static str), String> {
    match variant {
        "a7xx" => Ok(("A7xx", "A7xx", "vulkan.ad07xx.so")),
        "a7xx-oneui" => Ok(("A7xx-OneUI", "A7xx OneUI", "vulkan.ad07xx.so")),
        "a8xx" => Ok(("A8xx", "A8xx", "vulkan.ad08xx.so")),
        "a8xx-patched" => Ok(("A8xx-Patched", "A8xx Patched", "vulkan.ad08xx.so")),
        "unified" => Ok(("Unified", "Unified", "vulkan.clarust.so")),
        _ => Err(format!("VARIANT inválido: {variant}")),
    }
}

fn same_bytes(pkg: &Path, built: &Path, what: &str) -> Result<(), String> {
    let a = fs::read(pkg).map_err(|e| format!("{what} ({}): {e}", pkg.display()))?;
    let b = fs::read(built).map_err(|e| format!("{what} ({}): {e}", built.display()))?;
    if a != b {
        return Err(format!("{what}: el archivo del paquete difiere del compilado"));
    }
    Ok(())
}

/// Verify that the packaged ZIP has the right name, metadata and entrypoint.
pub fn verify_package(workdir: &Path, variant: &str) -> Result<(), String> {
    let (suffix, pretty, lib_name) = package_identity(variant)?;
    if lib_name == "libvulkan_clarust.so" {
        return Err("entrypoint no puede ser el Rust ICD shim".into());
    }

    let install_lib = workdir.join("install").join("lib");
    let pkg_dir = workdir.join("package");
    let archive = workdir.join(format!("Clarust-v.1.0_{suffix}.zip"));

    if !archive.is_file() {
        return Err(format!("falta el ZIP: {}", archive.display()));
    }

    let meta = fs::read_to_string(pkg_dir.join("meta.json"))
        .map_err(|e| format!("meta.json: {e}"))?;
    for needle in [
        format!("\"name\": \"Clarust-v.1.0 {pretty}\""),
        format!("\"libraryName\": \"{lib_name}\""),
    ] {
        if !meta.contains(&needle) {
            return Err(format!("meta.json: falta {needle}"));
        }
    }

    // WinScaler: the loader-facing library is the real Turnip. The Rust shim
    // is shipped only as an extra file, never as the entrypoint.
    same_bytes(
        &pkg_dir.join(lib_name),
        &install_lib.join("libvulkan_freedreno.so"),
        "entrypoint Turnip",
    )?;
    same_bytes(
        &pkg_dir.join("libvulkan_clarust.so"),
        &install_lib.join("libvulkan_clarust.so"),
        "Rust ICD shim",
    )?;

    let out = Command::new("unzip")
        .args(["-Z1"])
        .arg(&archive)
        .output()
        .map_err(|e| format!("unzip -Z1: {e}"))?;
    if !out.status.success() {
        return Err(format!("unzip -Z1 falló: {}", out.status));
    }
    let mut entries: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    entries.sort();
    let mut expected = vec![
        lib_name.to_string(),
        "libvulkan_clarust.so".to_string(),
        "meta.json".to_string(),
    ];
    expected.sort();
    if entries != expected {
        return Err(format!(
            "contenido del ZIP inesperado: {:?}, esperado {:?}",
            entries, expected
        ));
    }

    Ok(())
}
