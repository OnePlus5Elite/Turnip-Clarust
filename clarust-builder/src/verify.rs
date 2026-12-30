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

    if std::env::var("AIMAPPER_RUST").map(|v| v == "1").unwrap_or(false) {
        verify_rust_gralloc_inside_driver(workdir, &pkg_dir, &install_lib, &archive, lib_name)?;
    }

    Ok(())
}

const RUST_GRALLOC_MARKER: &[u8] = b"clarust-gralloc-aimapper-rs-v1";

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    let first = needle[0];
    haystack[..=haystack.len() - needle.len()]
        .iter()
        .enumerate()
        .any(|(i, &b)| b == first && &haystack[i..i + needle.len()] == needle)
}

/// Extra checks for AIMAPPER_RUST=1: the Rust backend must be linked INSIDE
/// Turnip's own driver binary, not shipped as a side library.
fn verify_rust_gralloc_inside_driver(
    workdir: &Path,
    pkg_dir: &Path,
    install_lib: &Path,
    archive: &Path,
    lib_name: &str,
) -> Result<(), String> {
    let install_turnip = install_lib.join("libvulkan_freedreno.so");
    let pkg_entry = pkg_dir.join(lib_name);

    let install_bytes = fs::read(&install_turnip)
        .map_err(|e| format!("read {}: {e}", install_turnip.display()))?;
    if !contains_subslice(&install_bytes, RUST_GRALLOC_MARKER) {
        return Err("AIMAPPER_RUST=1: маркер Rust gralloc не найден в install/lib/libvulkan_freedreno.so".into());
    }

    let pkg_bytes = fs::read(&pkg_entry)
        .map_err(|e| format!("read {}: {e}", pkg_entry.display()))?;
    if !contains_subslice(&pkg_bytes, RUST_GRALLOC_MARKER) {
        return Err(format!(
            "AIMAPPER_RUST=1: маркер Rust gralloc не найден в entrypoint пакета {}",
            pkg_entry.display()
        ));
    }

    // Read the entry straight out of the ZIP archive to prove the ZIP itself
    // contains the Rust-enabled Turnip binary.
    let zipped = Command::new("unzip")
        .arg("-p")
        .arg(archive)
        .arg(lib_name)
        .output()
        .map_err(|e| format!("unzip -p: {e}"))?;
    if !zipped.status.success() || zipped.stdout.len() != install_bytes.len() {
        return Err(format!(
            "unzip -p {} {} вернул {} байт (ожидалось {}), status {}",
            archive.display(),
            lib_name,
            zipped.stdout.len(),
            install_bytes.len(),
            zipped.status
        ));
    }
    if !contains_subslice(&zipped.stdout, RUST_GRALLOC_MARKER) {
        return Err(format!(
            "AIMAPPER_RUST=1: внутри ZIP {lib_name} нет маркера Rust gralloc"
        ));
    }

    // Unstripped build-tree .so: marker + defined u_gralloc_aimapper_create symbol.
    let unstripped = workdir
        .join("mesa")
        .join("build-android-aarch64/src/freedreno/vulkan/libvulkan_freedreno.so");
    if !unstripped.is_file() {
        return Err(format!("не найден unstripped драйвер {}", unstripped.display()));
    }
    let unstripped_bytes = fs::read(&unstripped)
        .map_err(|e| format!("read {}: {e}", unstripped.display()))?;
    if !contains_subslice(&unstripped_bytes, RUST_GRALLOC_MARKER) {
        return Err("маркер Rust gralloc не найден в unstripped libvulkan_freedreno.so".into());
    }

    let ndk_nm = workdir.join(
        "android-ndk-r29/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-nm",
    );
    let mut nm_cmd = if ndk_nm.is_file() {
        Command::new(&ndk_nm)
    } else {
        Command::new("nm")
    };
    let nm_out = nm_cmd
        .arg(&unstripped)
        .output()
        .map_err(|e| format!("nm {}: {e}", unstripped.display()))?;
    if !nm_out.status.success() {
        return Err(format!("nm {} завершился с ошибкой {}", unstripped.display(), nm_out.status));
    }
    let sym_text = String::from_utf8_lossy(&nm_out.stdout);
    let found_sym = sym_text.lines().any(|line| {
        let cols: Vec<&str> = line.split_whitespace().collect();
        cols.len() >= 2
            && cols[cols.len() - 1] == "u_gralloc_aimapper_create"
            && matches!(cols[cols.len() - 2], "t" | "T")
    });
    if !found_sym {
        return Err(format!(
            "в unstripped {} не найден определённый символ u_gralloc_aimapper_create (t/T)",
            unstripped.display()
        ));
    }

    println!(
        "OK AIMAPPER_RUST=1: Rust gralloc вшит внутрь драйвера ({lib_name} в ZIP, символ u_gralloc_aimapper_create и маркер на месте)"
    );
    Ok(())
}
