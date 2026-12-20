#[allow(dead_code)]
pub mod util;
pub mod proven;
#[allow(dead_code)]
pub mod android_gralloc;
#[allow(dead_code)]
pub mod android_ubwc;
#[allow(dead_code)]
pub mod android_aimapper;
pub mod android_ndk;
#[allow(dead_code)]
pub mod a7xx;
#[allow(dead_code)]
pub mod a8xx;

use std::path::Path;
use util::PatchError;

#[allow(dead_code)]
pub fn apply_variant(repo: &Path, variant: &str) -> Result<(), PatchError> {
    match variant {
        "a7xx" | "a7xx-oneui" | "a8xx" | "a8xx-patched" | "unified" => {}
        _ => return Err(PatchError::Msg(format!("VARIANT inválido: {variant} (use a7xx, a7xx-oneui, a8xx, a8xx-patched ou unified)"))),
    }

    let apply_patch = |rel: &str| -> Result<(), PatchError> {
        let patch_file = repo.join("patches").join(rel);
        util::log(&format!("Aplicando {}...", rel));
        util::git_apply_check(&patch_file)?;
        util::git_apply(&patch_file)?;
        Ok(())
    };

    // apply_android_infra
    android_gralloc::apply()?;
    android_aimapper::apply(repo)?;
    android_ubwc::apply()?;

    match variant {
        "a7xx" => {
            apply_patch("a7xx/0002-mr45752-a7xx-gen1-fixes.patch")?;
            apply_patch("a7xx/0003-re-engine-a6xx-a7xx-gen1.patch")?;
        }
        "a7xx-oneui" => {
            apply_patch("a7xx/0002-mr45752-a7xx-gen1-fixes.patch")?;
            apply_patch("a7xx/0003-re-engine-a6xx-a7xx-gen1.patch")?;
            apply_patch("a7xx/0001-oneui-ubwc-hint.patch")?;
        }
        "a8xx" => {
            apply_extra_common(repo, &apply_patch)?;
            a8xx::apply(repo, false, &apply_patch)?;
        }
        "a8xx-patched" => {
            apply_extra_common(repo, &apply_patch)?;
            a8xx::apply(repo, true, &apply_patch)?;
        }
        "unified" => {
            apply_extra_common(repo, &apply_patch)?;
            apply_patch("a6xx/0001-tu-a6xx-disable-d32s8-lrz-fast-clear.patch")?;
            a7xx::apply_gen1_quirks()?;
            a8xx::apply(repo, true, &apply_patch)?;
        }
        _ => unreachable!(),
    }

    // sanity check: python3 -m py_compile equivalent is not needed (we didn't generate python).
    // but we should ensure freedreno_devices.py parses as UTF-8 and is non-empty.
    let dev = Path::new("src/freedreno/common/freedreno_devices.py");
    if dev.exists() {
        let _ = fs::read_to_string(dev).map_err(|e| PatchError::Msg(format!("freedreno_devices.py unreadable: {e}")))?;
    }
    Ok(())
}

#[allow(dead_code)]
fn apply_extra_common<F>(repo: &Path, apply_patch: &F) -> Result<(), PatchError>
where
    F: Fn(&str) -> Result<(), PatchError>,
{
    let _ = repo;
    apply_patch("a6xx/0002-kgsl-context-recovery.patch")?;
    apply_patch("common/tu-vauzi-mutable-ubwc.patch")?;
    Ok(())
}

use std::fs;
