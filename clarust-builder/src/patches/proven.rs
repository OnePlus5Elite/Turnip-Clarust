//! Patching sequence used by the verified build path (`build_turnip.sh`).
//!
//! The hand-written ports in the sibling modules are kept for experimentation,
//! but CI must use this module: it delegates the actual source edits to
//! `clarust-patcher`, the same Rust code that produced the working packages.

use std::fs;
use std::path::{Path, PathBuf};

use crate::patches::util::{self, PatchError};

// Compile the verified patcher implementation into this binary instead of
// linking a separate rlib: the phone's proot layer turns rustc's rlib into a
// character device, which breaks bin+lib packages at link time.
#[path = "../../../clarust-patcher/src/patcher.rs"]
mod patcher_impl;

fn patcher(command: &str) -> Result<(), PatchError> {
    let args = vec!["clarust-patcher".to_string(), command.to_string()];
    if !patcher_impl::run(&args) {
        return Err(PatchError::Msg(format!("clarust-patcher {command} failed")));
    }
    Ok(())
}

fn apply_patch(repo: &Path, rel: &str) -> Result<(), PatchError> {
    let patch_file = repo.join("patches").join(rel);
    util::log(&format!("Aplicando {rel}..."));
    util::git_apply_check(&patch_file)?;
    util::git_apply(&patch_file)?;
    Ok(())
}

fn apply_android_infra() -> Result<(), PatchError> {
    patcher("fix_gralloc_flushall")?;
    patcher("add_aimapper_gralloc")?;
    patcher("add_ubwc_swapchain_usage")?;

    let gralloc_h = util::read_text(Path::new("src/util/u_gralloc/u_gralloc.h"))?;
    if !gralloc_h.contains("U_GRALLOC_TYPE_AIMAPPER") {
        return Err(PatchError::Msg(
            "U_GRALLOC_TYPE_AIMAPPER missing after add_aimapper_gralloc".into(),
        ));
    }
    let tu_device = util::read_text(Path::new("src/freedreno/vulkan/tu_device.cc"))?;
    if !tu_device.contains("vk_memory_budget_used(physical_device->memory_budget, 0)") {
        return Err(PatchError::Msg(
            "vk_memory_budget_used check missing in tu_device.cc".into(),
        ));
    }
    Ok(())
}

fn apply_extra_common(repo: &Path) -> Result<(), PatchError> {
    apply_patch(repo, "a6xx/0002-kgsl-context-recovery.patch")?;
    apply_patch(repo, "common/tu-vauzi-mutable-ubwc.patch")?;
    Ok(())
}

fn apply_a8xx(repo: &Path, patched: bool) -> Result<(), PatchError> {
    apply_patch(repo, "a8xx/0001-device-compatibility.patch")?;
    patcher("apply_a8xx_gpus")?;
    patcher("a8xx_gpu_ids")?;

    if patched {
        let dir = repo.join("patches/a8xx/mesh-and-compute");
        let mut files: Vec<PathBuf> = fs::read_dir(&dir)?
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("patch"))
            .collect();
        files.sort();
        for path in files {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or_else(|| PatchError::Msg(format!("bad patch name: {}", path.display())))?;
            apply_patch(repo, &format!("a8xx/mesh-and-compute/{name}"))?;
        }
        apply_patch(repo, "a8xx/0002-scope-pipeline-and-mesh-to-a8xx.patch")?;
    }

    patcher("restore_gen8_profiles")?;
    patcher("apply_a8xx_cat4_rpt")?;
    patcher("a8xx_resolve_cr_cntl")?;
    patcher("a8xx_lrz_color_mask")?;

    let devices = util::read_text(Path::new("src/freedreno/common/freedreno_devices.py"))?;
    for needle in [
        "name=\"Adreno (TM) 825\"",
        "0x44041430",
        "0x44051431",
    ] {
        if !devices.contains(needle) {
            return Err(PatchError::Msg(format!(
                "A8xx verification failed: missing {needle} in freedreno_devices.py"
            )));
        }
    }
    Ok(())
}

pub fn apply(repo: &Path, variant: &str) -> Result<(), PatchError> {
    match variant {
        "a7xx" | "a7xx-oneui" | "a8xx" | "a8xx-patched" | "unified" => {}
        _ => {
            return Err(PatchError::Msg(format!("VARIANT inválido: {variant}")));
        }
    }

    apply_android_infra()?;

    match variant {
        "a7xx" => {
            apply_patch(repo, "a7xx/0002-mr45752-a7xx-gen1-fixes.patch")?;
            apply_patch(repo, "a7xx/0003-re-engine-a6xx-a7xx-gen1.patch")?;
        }
        "a7xx-oneui" => {
            apply_patch(repo, "a7xx/0002-mr45752-a7xx-gen1-fixes.patch")?;
            apply_patch(repo, "a7xx/0003-re-engine-a6xx-a7xx-gen1.patch")?;
            apply_patch(repo, "a7xx/0001-oneui-ubwc-hint.patch")?;
        }
        "a8xx" => {
            apply_extra_common(repo)?;
            apply_a8xx(repo, false)?;
        }
        "a8xx-patched" => {
            apply_extra_common(repo)?;
            apply_a8xx(repo, true)?;
        }
        "unified" => {
            apply_extra_common(repo)?;
            apply_patch(repo, "a6xx/0001-tu-a6xx-disable-d32s8-lrz-fast-clear.patch")?;
            patcher("apply_a7xx_gen1_quirks")?;
            apply_a8xx(repo, true)?;
        }
        _ => unreachable!(),
    }

    patcher("validate_freedreno_devices")?;
    Ok(())
}
