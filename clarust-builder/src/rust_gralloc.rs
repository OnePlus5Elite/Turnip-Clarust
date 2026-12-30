//! Optional Rust backend for `u_gralloc_aimapper` (branch `rust-gralloc`).
//!
//! Enabled only when `AIMAPPER_RUST=1`. Otherwise Mesa is built exactly as
//! before with `u_gralloc_aimapper.c`.
//!
//! How it works:
//! 1. NDK clang checks `_Static_assert`s for every C ABI struct/constant that
//!    the Rust module mirrors, against the real Mesa headers.
//! 2. `cargo rustc --emit=obj` compiles `gralloc-aimapper-rs` into a single
//!    freestanding `.o` (no bundled `core`/`std` object members).
//! 3. `llvm-nm` confirms the `.o` exports `u_gralloc_aimapper_create` and has
//!    zero unresolved Rust-mangled symbols.
//! 4. The `.o` is added to `files_u_gralloc` of `_libmesa_u_gralloc` (and the C
//!    file's entry is removed from `files_u_gralloc`), so it is archived into
//!    `lib_mesa_u_gralloc.a` and linked directly into `libvulkan_freedreno.so`
//!    inside Mesa itself — no separate `.so` next to the driver.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

pub const RUST_GRALLOC_MARKER: &[u8] = b"clarust-gralloc-aimapper-rs-v1";

pub fn enabled() -> bool {
    env::var("AIMAPPER_RUST").map(|v| v == "1").unwrap_or(false)
}

pub fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    let first = needle[0];
    haystack[..=haystack.len() - needle.len()]
        .iter()
        .enumerate()
        .any(|(i, &b)| b == first && &haystack[i..i + needle.len()] == needle)
}

fn run_capture(cmd: &mut Command, what: &str) -> Result<String, String> {
    let out = cmd
        .output()
        .map_err(|e| format!("{what}: не удалось запустить: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        return Err(format!(
            "{what}: команда завершилась с ошибкой ({})\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}",
            out.status
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn find_clang(ndk_bin: &Path) -> Result<(u32, PathBuf), String> {
    for v in [36u32, 35, 34] {
        let p = ndk_bin.join(format!("aarch64-linux-android{v}-clang"));
        if p.exists() {
            return Ok((v, p));
        }
    }
    Err(format!(
        "Clang Android aarch64 не найден в {} (искали версии 36, 35, 34)",
        ndk_bin.display()
    ))
}

fn verify_abi_with_ndk_clang(clang: &Path, mesa_dir: &Path, workdir: &Path) -> Result<(), String> {
    let abi_c = workdir.join("rust-gralloc-abi-check.c");
    fs::write(&abi_c, ABI_CHECK_SOURCE).map_err(|e| format!("write {}: {e}", abi_c.display()))?;

    let include = mesa_dir.join("include");
    let android_stub = include.join("android_stub");
    let drm_uapi = include.join("drm-uapi");
    let src = mesa_dir.join("src");
    let u_gralloc_inc = src.join("util/u_gralloc");
    let gallium_inc = src.join("gallium/include");

    let mut cmd = Command::new(clang);
    cmd.arg("-fsyntax-only")
        .arg("-std=c11")
        .arg("-D__ANDROID__")
        .arg("-Wno-error")
        .arg("-Wno-deprecated-declarations")
        .arg("-I").arg(&include)
        .arg("-I").arg(&android_stub)
        .arg("-I").arg(&drm_uapi)
        .arg("-I").arg(&src)
        .arg("-I").arg(&u_gralloc_inc)
        .arg("-I").arg(&gallium_inc)
        .arg(&abi_c);
    run_capture(&mut cmd, "NDK clang ABI check (_Static_assert)")?;
    println!("rust-gralloc: ABI _Static_assert проверены компилятором NDK clang");
    Ok(())
}

fn build_rust_object(workdir: &Path, ndk_bin: &Path, cver: u32, repo: &Path) -> Result<PathBuf, String> {
    let crate_dir = repo.join("gralloc-aimapper-rs");
    if !crate_dir.join("Cargo.toml").is_file() {
        return Err(format!("не найден {}", crate_dir.join("Cargo.toml").display()));
    }

    let target_dir = workdir.join("gralloc-rs-target");
    if target_dir.exists() {
        fs::remove_dir_all(&target_dir)
            .map_err(|e| format!("clean {}: {e}", target_dir.display()))?;
    }
    let cargo_home = env::var("CARGO_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| workdir.join(".cargo-home"));
    let linker = ndk_bin.join(format!("aarch64-linux-android{cver}-clang"));
    let llvm_ar = ndk_bin.join("llvm-ar");
    let llvm_nm = ndk_bin.join("llvm-nm");

    let mut cmd = Command::new("cargo");
    cmd.args(["rustc", "--release", "--lib", "--target", "aarch64-linux-android"])
        .arg("--target-dir").arg(&target_dir)
        .args(["--", "--emit=obj"])
        .current_dir(&crate_dir)
        .env("CARGO_HOME", &cargo_home)
        .env("CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER", &linker)
        .env("AR_aarch64_linux_android", &llvm_ar);
    run_capture(&mut cmd, "cargo rustc gralloc-aimapper-rs (--emit=obj)")?;

    let deps_dir = target_dir.join("aarch64-linux-android/release/deps");
    let mut candidates: Vec<(SystemTime, PathBuf)> = Vec::new();
    for entry in fs::read_dir(&deps_dir)
        .map_err(|e| format!("read_dir {}: {e}", deps_dir.display()))?
    {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("gralloc_aimapper_rs-") && name.ends_with(".o") {
            let mtime = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            candidates.push((mtime, entry.path()));
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    if candidates.len() != 1 {
        return Err(format!(
            "ожидался ровно один gralloc_aimapper_rs-*.o (codegen-units=1), найдено {} в {}",
            candidates.len(),
            deps_dir.display()
        ));
    }
    let obj = candidates.into_iter().next().map(|(_, p)| p).unwrap();

    // Must export u_gralloc_aimapper_create.
    let mut nm_def = Command::new(&llvm_nm);
    nm_def.args(["--defined-only"]).arg(&obj);
    let defs = run_capture(&mut nm_def, "llvm-nm --defined-only")?;
    if !defs.lines().any(|l| l.split_whitespace().last() == Some("u_gralloc_aimapper_create")) {
        return Err(format!("в {} нет символа u_gralloc_aimapper_create:\n{defs}", obj.display()));
    }

    // Must not require any Rust-mangled symbols from core/std.
    let mut nm_undef = Command::new(&llvm_nm);
    nm_undef.args(["-u"]).arg(&obj);
    let undefs = run_capture(&mut nm_undef, "llvm-nm -u")?;
    for line in undefs.lines() {
        let sym = line.split_whitespace().last().unwrap_or("");
        if sym.starts_with("_Z") || sym.starts_with("_R") || sym == "rust_eh_personality" {
            return Err(format!(
                "объект {} ссылается на неразрешённый символ рантайма Rust `{sym}` (нужен freestanding no_std)",
                obj.display()
            ));
        }
    }

    Ok(obj)
}

pub fn apply(repo: &Path, workdir: &Path, mesa_dir: &Path, ndk_bin: &Path) -> Result<(), String> {
    println!("AIMAPPER_RUST=1: интегрируем Rust AIMapper gralloc внутрь драйвера Mesa...");

    let (cver, clang) = find_clang(ndk_bin)?;
    verify_abi_with_ndk_clang(&clang, mesa_dir, workdir)?;
    let obj = build_rust_object(workdir, ndk_bin, cver, repo)?;

    let obj_bytes = fs::read(&obj).map_err(|e| format!("read {}: {e}", obj.display()))?;
    if !contains_subslice(&obj_bytes, RUST_GRALLOC_MARKER) {
        return Err(format!(
            "маркер clarust-gralloc-aimapper-rs-v1 не найден в скомпилированном {}",
            obj.display()
        ));
    }

    let u_gralloc_dir = mesa_dir.join("src/util/u_gralloc");
    if !u_gralloc_dir.is_dir() {
        return Err(format!("нет каталога {}", u_gralloc_dir.display()));
    }
    let prebuilt_obj = u_gralloc_dir.join("gralloc_aimapper_rs_prebuilt.o");
    fs::copy(&obj, &prebuilt_obj).map_err(|e| format!("copy .o -> {}: {e}", prebuilt_obj.display()))?;

    let meson_path = u_gralloc_dir.join("meson.build");
    let meson_orig = fs::read_to_string(&meson_path)
        .map_err(|e| format!("read {}: {e}", meson_path.display()))?;
    let meson = patch_meson_build(&meson_orig)
        .map_err(|e| format!("{}: {e}", meson_path.display()))?;

    fs::write(&meson_path, meson).map_err(|e| format!("write {}: {e}", meson_path.display()))?;
    println!(
        "rust-gralloc: {} подключён в lib_mesa_u_gralloc (C-файл исключён из сборки Mesa; копия исходника в Mesa оставлена нетронутой)",
        prebuilt_obj.display()
    );
    Ok(())
}

/// Transform `src/util/u_gralloc/meson.build` (after `add_aimapper_gralloc` ran)
/// so `lib_mesa_u_gralloc.a` contains our Rust `.o` instead of compiling
/// `u_gralloc_aimapper.c`. Pure function so it is unit-testable.
fn patch_meson_build(meson_orig: &str) -> Result<String, String> {
    let c_entry = "  'u_gralloc_aimapper.c',\n";
    if meson_orig.matches(c_entry).count() != 1 {
        return Err(format!(
            "ожидалась ровно одна строка `{}` — add_aimapper_gralloc не применился или upstream изменился; останавливаемся, чтобы не собрать не тот бэкенд",
            c_entry.trim()
        ));
    }

    let mut meson = meson_orig.replacen(c_entry, "", 1);
    if meson.contains("u_gralloc_aimapper.c") {
        return Err(
            "осталась другая ссылка на u_gralloc_aimapper.c — отказываемся продолжать, чтобы C и Rust не попали в сборку одновременно"
                .into(),
        );
    }

    let srcs_anchor = "  [files_u_gralloc],";
    if meson.matches(srcs_anchor).count() != 1 {
        return Err(format!("якорь `{srcs_anchor}` не найден или не уникален"));
    }
    meson = meson.replacen(srcs_anchor, "  [files_u_gralloc, _gralloc_aimapper_rs_obj],", 1);

    let lib_anchor = "_libmesa_u_gralloc = static_library(";
    if meson.matches(lib_anchor).count() != 1 {
        return Err(format!("якорь `{lib_anchor}` не найден или не уникален"));
    }
    let ct_block = "_gralloc_aimapper_rs_obj = custom_target(\n  'gralloc_aimapper_rs_obj',\n  input : files('gralloc_aimapper_rs_prebuilt.o'),\n  output : 'gralloc_aimapper_rs.o',\n  command : [find_program('cp'), '@INPUT@', '@OUTPUT@'],\n  build_by_default : true,\n)\n\n";
    meson = meson.replacen(lib_anchor, &format!("{ct_block}{lib_anchor}"), 1);

    Ok(meson)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL_MESON_SNIPPET: &str = "\
files_u_gralloc = files(
  'u_gralloc.c',
  'u_gralloc_internal.c',
  'u_gralloc_fallback.c',
  'u_gralloc_cros_api.c',
  'u_gralloc_libdrm.c',
  'u_gralloc_qcom.c',
  'u_gralloc_aimapper.c',
)

_libmesa_u_gralloc = static_library(
  '_mesa_u_gralloc',
  [files_u_gralloc],
  include_directories : [inc_include, inc_util],
  dependencies : deps_for_u_gralloc,
  gnu_symbol_visibility : 'hidden',
  build_by_default : true,
)

idep_u_gralloc = declare_dependency(
  link_with: _libmesa_u_gralloc,
  dependencies: deps_for_u_gralloc,
)
";

    #[test]
    fn patches_real_meson_structure() {
        let out = patch_meson_build(REAL_MESON_SNIPPET).expect("patch should succeed");
        assert!(!out.contains("'u_gralloc_aimapper.c'"));
        assert!(out.contains("  'u_gralloc_qcom.c',\n)"));
        assert!(out.contains("  [files_u_gralloc, _gralloc_aimapper_rs_obj],"));
        assert!(out.contains("custom_target("));
        assert!(out.contains("input : files('gralloc_aimapper_rs_prebuilt.o')"));
        assert!(out.contains("output : 'gralloc_aimapper_rs.o'"));
        assert!(out.contains("build_by_default : true,"));
        assert!(out.contains("  link_with: _libmesa_u_gralloc,"));
        assert!(!out.contains("link_whole"));
        // custom_target block must be declared before static_library uses it
        let ct_pos = out.find("_gralloc_aimapper_rs_obj = custom_target(").unwrap();
        let lib_pos = out.find("_libmesa_u_gralloc = static_library(").unwrap();
        let use_pos = out.find("[files_u_gralloc, _gralloc_aimapper_rs_obj]").unwrap();
        assert!(ct_pos < lib_pos && lib_pos < use_pos);
    }

    #[test]
    fn rejects_when_patcher_did_not_add_c_entry() {
        let no_c = REAL_MESON_SNIPPET.replace("  'u_gralloc_aimapper.c',\n", "");
        assert!(patch_meson_build(&no_c).is_err());
    }

    #[test]
    fn rejects_duplicate_aimapper_entry() {
        let twice = REAL_MESON_SNIPPET.replace(
            "  'u_gralloc_aimapper.c',\n",
            "  'u_gralloc_aimapper.c',\n  'u_gralloc_aimapper.c',\n",
        );
        assert!(patch_meson_build(&twice).is_err());
    }

    #[test]
    fn rejects_leftover_c_reference_elsewhere() {
        let extra = format!("{REAL_MESON_SNIPPET}\nmessage('u_gralloc_aimapper.c')\n");
        assert!(patch_meson_build(&extra).is_err());
    }

    #[test]
    fn contains_subslice_works() {
        assert!(contains_subslice(b"hello clarust-gralloc-aimapper-rs-v1!", RUST_GRALLOC_MARKER));
        assert!(!contains_subslice(b"clarust", RUST_GRALLOC_MARKER));
        assert!(!contains_subslice(b"", RUST_GRALLOC_MARKER));
    }
}

const ABI_CHECK_SOURCE: &str = r#"
#include <stddef.h>
#include <stdint.h>
#include <stdalign.h>
#include "u_gralloc_internal.h"
#include "util/log.h"
#include "drm-uapi/drm_fourcc.h"

#include <dirent.h>
#include <dlfcn.h>
_Static_assert(offsetof(struct dirent, d_name) == 19, "dirent.d_name offset");
_Static_assert(sizeof(struct dirent) == 280, "dirent size");
_Static_assert(RTLD_NOW == 2, "RTLD_NOW");

typedef int32_t (*get_std_md_fn)(const native_handle_t *, int64_t, void *, size_t);
typedef struct {
   void *importBuffer, *freeBuffer, *getTransportSize, *lock, *unlock,
        *flushLockedBuffer, *rereadLockedBuffer, *getMetadata;
   get_std_md_fn getStandardMetadata;
   void *setMetadata, *setStandardMetadata, *listSupportedMetadataTypes,
        *dumpBuffer, *dumpAllBuffers, *getReservedRegion;
} ABICheckAIMapperV5;
typedef struct {
   alignas(alignof(max_align_t)) uint32_t version;
   ABICheckAIMapperV5 v5;
} ABICheckAIMapper;

_Static_assert(sizeof(struct u_gralloc_ops) == 32, "u_gralloc_ops size");
_Static_assert(sizeof(struct u_gralloc) == 40, "u_gralloc size");
_Static_assert(offsetof(struct u_gralloc, type) == 32, "u_gralloc.type");
_Static_assert(sizeof(struct u_gralloc_buffer_handle) == 16, "handle size");
_Static_assert(offsetof(struct u_gralloc_buffer_handle, handle) == 0, "handle.handle");
_Static_assert(offsetof(struct u_gralloc_buffer_handle, hal_format) == 8, "handle.hal_format");
_Static_assert(offsetof(struct u_gralloc_buffer_handle, pixel_stride) == 12, "handle.pixel_stride");
_Static_assert(sizeof(struct u_gralloc_buffer_basic_info) == 88, "basic_info size");
_Static_assert(offsetof(struct u_gralloc_buffer_basic_info, drm_fourcc) == 0, "bi.drm_fourcc");
_Static_assert(offsetof(struct u_gralloc_buffer_basic_info, modifier) == 8, "bi.modifier");
_Static_assert(offsetof(struct u_gralloc_buffer_basic_info, num_planes) == 16, "bi.num_planes");
_Static_assert(offsetof(struct u_gralloc_buffer_basic_info, fds) == 20, "bi.fds");
_Static_assert(offsetof(struct u_gralloc_buffer_basic_info, offsets) == 36, "bi.offsets");
_Static_assert(offsetof(struct u_gralloc_buffer_basic_info, strides) == 52, "bi.strides");
_Static_assert(offsetof(struct u_gralloc_buffer_basic_info, alloc_size) == 72, "bi.alloc_size");
_Static_assert(offsetof(struct u_gralloc_buffer_basic_info, layer_count) == 80, "bi.layer_count");
_Static_assert(sizeof(struct u_gralloc_buffer_color_info) == 16, "color_info size");
_Static_assert(sizeof(native_handle_t) == 12, "native_handle_t size");
_Static_assert(offsetof(native_handle_t, numFds) == 4, "native_handle.numFds");
_Static_assert(offsetof(native_handle_t, numInts) == 8, "native_handle.numInts");
_Static_assert(offsetof(native_handle_t, data) == 12, "native_handle.data");

_Static_assert(sizeof(ABICheckAIMapperV5) == 120, "AIMapperV5 size");
_Static_assert(sizeof(ABICheckAIMapper) == 128, "AIMapper size");
_Static_assert(_Alignof(ABICheckAIMapper) == 16, "AIMapper align");
_Static_assert(offsetof(ABICheckAIMapper, version) == 0, "AIMapper.version");
_Static_assert(offsetof(ABICheckAIMapper, v5) == 8, "AIMapper.v5");

_Static_assert(MESA_LOG_ERROR == 0, "MESA_LOG_ERROR");
_Static_assert(MESA_LOG_WARN == 1, "MESA_LOG_WARN");
_Static_assert(MESA_LOG_INFO == 2, "MESA_LOG_INFO");
_Static_assert(__DRI_YUV_COLOR_SPACE_ITU_REC601 == 0x327F, "rec601");
_Static_assert(__DRI_YUV_COLOR_SPACE_ITU_REC709 == 0x3280, "rec709");
_Static_assert(__DRI_YUV_COLOR_SPACE_ITU_REC2020 == 0x3281, "rec2020");
_Static_assert(__DRI_YUV_FULL_RANGE == 0x3282, "full");
_Static_assert(__DRI_YUV_NARROW_RANGE == 0x3283, "narrow");
_Static_assert(__DRI_YUV_CHROMA_SITING_0 == 0x3284, "siting0");
_Static_assert(__DRI_YUV_CHROMA_SITING_0_5 == 0x3285, "siting05");
_Static_assert(DRM_FORMAT_MOD_INVALID == 0x00FFFFFFFFFFFFFFULL, "mod invalid");
_Static_assert(DRM_FORMAT_MOD_QCOM_COMPRESSED == 0x0500000000000001ULL, "mod qcom ubwc");
"#;
