use std::fs;
use std::path::Path;
use crate::patches::util::{self, PatchError};

pub fn apply(repo: &Path) -> Result<(), PatchError> {
    let gralloc_dir = Path::new("src/util/u_gralloc");
    let src_name = "u_gralloc_aimapper.c";
    let src_path = repo.join("patches/android/aimapper").join(src_name);

    if !gralloc_dir.is_dir() {
        util::warn(&format!("{} missing - u_gralloc restructured upstream?", gralloc_dir.display()));
        println!("add_aimapper_gralloc: done (nothing to do)");
        return Ok(());
    }
    if !src_path.exists() {
        return Err(PatchError::Msg(format!("companion source {} not found", src_path.display())));
    }
    let dst = gralloc_dir.join(src_name);
    fs::copy(&src_path, &dst)?;
    println!("  {}: backend source installed", dst.display());

    util::edit_soft(
        &gralloc_dir.join("meson.build"),
        "  'u_gralloc_qcom.c',\n)",
        "  'u_gralloc_qcom.c',\n  'u_gralloc_aimapper.c',\n)",
        "meson source list",
    )?;

    util::edit_soft(
        &gralloc_dir.join("u_gralloc.h"),
        "   U_GRALLOC_TYPE_GRALLOC4,\n   U_GRALLOC_TYPE_CROS,",
        "   U_GRALLOC_TYPE_GRALLOC4,\n   /* IMapper5 stable-C, loaded as an SP-HAL. Works without libui, so it is\n    * the only real backend available under android-stub=true. */\n   U_GRALLOC_TYPE_AIMAPPER,\n   U_GRALLOC_TYPE_CROS,",
        "u_gralloc_type enum",
    )?;

    util::edit_soft(
        &gralloc_dir.join("u_gralloc_internal.h"),
        "extern struct u_gralloc *u_gralloc_qcom_create(void);",
        "extern struct u_gralloc *u_gralloc_aimapper_create(void);\nextern struct u_gralloc *u_gralloc_qcom_create(void);",
        "create() declaration",
    )?;

    util::edit_soft(
        &gralloc_dir.join("u_gralloc.c"),
        "   {.type = U_GRALLOC_TYPE_LIBDRM, .create = u_gralloc_libdrm_create},",
        "   {.type = U_GRALLOC_TYPE_AIMAPPER, .create = u_gralloc_aimapper_create},\n   {.type = U_GRALLOC_TYPE_LIBDRM, .create = u_gralloc_libdrm_create},",
        "backend selection table",
    )?;

    println!("add_aimapper_gralloc: done");
    Ok(())
}
