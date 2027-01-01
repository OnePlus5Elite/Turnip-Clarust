//! Optional Rust backend for Mesa FDL (`src/freedreno/fdl`), branch `rust-fdl`.
//!
//! Enabled only when `TURNIP_RUST_FDL=1`. Otherwise (`0` or unset) `apply` and
//! `verify_abi_after_meson` return immediately before touching anything, and
//! Mesa is built with the stock C files (`fd6_format_table.c`, `fd6_layout.c`,
//! `freedreno_layout.c`).
//!
//! When enabled:
//! 1. `cargo rustc --release --lib --target aarch64-linux-android -- --emit=obj`
//!    compiles `freedreno-fdl-rs` into one freestanding `.o` (no rlib/core members).
//! 2. `llvm-nm` verifies all 16 FDL functions + `RUST_FDL_MARKER` are exported and
//!    that undefined symbols are only expected C/Mesa functions (no Rust runtime).
//! 3. The `.o` is copied to `src/freedreno/fdl/fdl_rs_prebuilt.o` and linked via
//!    `custom_target` into `libfreedreno_layout` in place of the three C entries.
//!    The three C source files themselves are left byte-for-byte untouched.
//! 4. After `meson setup`, `verify_abi_after_meson` builds one remaining C object
//!    (`fd5_layout.c`) so meson's generated headers exist, then runs NDK clang
//!    `-fsyntax-only` on `_Static_assert`s with `fd5_layout.c`'s exact compile
//!    flags (from `compile_commands.json`) to verify every struct offset, size
//!    and constant mirrored in Rust against the real Mesa headers.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const RUST_FDL_MARKER: &[u8] = b"clarust-fdl-rs-v1\0";

pub const FDL_EXPORTED_SYMBOLS: [&str; 16] = [
    "fd6_color_format",
    "fd6_color_format_supported",
    "fd6_color_swap",
    "fd6_pipe2depth",
    "fd6_texture_format",
    "fd6_texture_format_supported",
    "fd6_texture_swap",
    "fd6_vertex_format",
    "fd6_vertex_swap",
    "fdl6_get_ubwc_blockwidth",
    "fdl6_layout_image",
    "fdl6_layout_multiplanar_image",
    "fdl_dump_layout",
    "fdl_get_sparse_block_size",
    "fdl_layout_buffer",
    "fdl_tile_mode_desc",
];

const FDL_C_LINES: [&str; 3] = [
    "    'fd6_format_table.c',\n",
    "    'fd6_layout.c',\n",
    "    'freedreno_layout.c',\n",
];

fn env_value_enabled(v: Option<&str>) -> bool {
    v == Some("1")
}

pub fn enabled() -> bool {
    env_value_enabled(env::var("TURNIP_RUST_FDL").ok().as_deref())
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

fn collect_rust_objects(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "incremental" {
                collect_rust_objects(&path, out)?;
            }
        } else if name.starts_with("freedreno_fdl_rs-") && name.ends_with(".o") {
            out.push(path);
        }
    }
    Ok(())
}

fn build_rust_object(workdir: &Path, ndk_bin: &Path, repo: &Path) -> Result<PathBuf, String> {
    let workdir_abs = workdir.canonicalize().map_err(|e| format!("canonicalize {}: {e}", workdir.display()))?;
    let workdir = workdir_abs.as_path();
    let repo_abs = repo.canonicalize().map_err(|e| format!("canonicalize {}: {e}", repo.display()))?;
    let repo = repo_abs.as_path();
    let crate_dir = repo.join("freedreno-fdl-rs");
    if !crate_dir.join("Cargo.toml").is_file() || !crate_dir.join("src/lib.rs").is_file() {
        return Err(format!("не найден crate {}", crate_dir.display()));
    }

    let (cver, _clang) = find_clang(ndk_bin)?;
    let target_dir = workdir.join("fdl-rs-target");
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
        .env("CARGO_INCREMENTAL", "0")
        .env("CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER", &linker)
        .env("AR_aarch64_linux_android", &llvm_ar);
    run_capture(&mut cmd, "cargo rustc freedreno-fdl-rs (--emit=obj)")?;

    let release_dir = target_dir.join("aarch64-linux-android/release");
    let mut candidates = Vec::new();
    collect_rust_objects(&release_dir, &mut candidates)
        .map_err(|e| format!("поиск .o в {}: {e}", release_dir.display()))?;
    candidates.sort();
    if candidates.len() != 1 {
        return Err(format!(
            "ожидался ровно один freedreno_fdl_rs-*.o (codegen-units=1), найдено {} в {}: {:?}",
            candidates.len(),
            release_dir.display(),
            candidates
        ));
    }
    let obj = candidates[0].clone();

    // 1) All 16 FDL functions + marker must be defined (global text / rodata).
    let mut nm_def = Command::new(&llvm_nm);
    nm_def.args(["--defined-only"]).arg(&obj);
    let defs = run_capture(&mut nm_def, "llvm-nm --defined-only")?;
    for sym in FDL_EXPORTED_SYMBOLS {
        let found = defs.lines().any(|l| {
            let parts: Vec<&str> = l.split_whitespace().collect();
            parts.len() >= 3 && parts[parts.len() - 1] == sym && (parts[parts.len() - 2] == "T" || parts[parts.len() - 2] == "t")
        });
        if !found {
            return Err(format!("в {} не найден экспорт функции {sym}:\n{defs}", obj.display()));
        }
    }
    let marker_sym_ok = defs.lines().any(|l| l.split_whitespace().last() == Some("RUST_FDL_MARKER"));
    if !marker_sym_ok {
        return Err(format!("в {} не найден символ RUST_FDL_MARKER:\n{defs}", obj.display()));
    }

    // 2) Undefined symbols: only expected C/Mesa symbols, no Rust runtime.
    let mut nm_undef = Command::new(&llvm_nm);
    nm_undef.args(["-u"]).arg(&obj);
    let undefs = run_capture(&mut nm_undef, "llvm-nm -u")?;
    const ALLOWED_UNDEF: [&str; 10] = [
        "util_format_description",
        "fprintf",
        "stderr",
        "memcpy",
        "memmove",
        "memset",
        "memcmp",
        "bcmp",
        "__stack_chk_guard",
        "__stack_chk_fail",
    ];
    for line in undefs.lines() {
        let sym = line.split_whitespace().last().unwrap_or("");
        if sym.is_empty() {
            continue;
        }
        if !ALLOWED_UNDEF.contains(&sym) {
            return Err(format!(
                "объект {} ссылается на недопустимый/неожиданный символ `{sym}` (разрешены только {:?}):\n{undefs}",
                obj.display(), ALLOWED_UNDEF
            ));
        }
    }

    Ok(obj)
}

pub fn apply(repo: &Path, workdir: &Path, mesa_dir: &Path, ndk_bin: &Path) -> Result<(), String> {
    if !enabled() {
        return Ok(());
    }
    println!("TURNIP_RUST_FDL=1: подключаем Rust FDL внутрь libfreedreno_layout...");

    let fdl_dir = mesa_dir.join("src/freedreno/fdl");
    if !fdl_dir.is_dir() {
        return Err(format!("нет каталога {}", fdl_dir.display()));
    }

    // Snapshot the 3 C sources; we only remove them from meson sources, never edit them.
    let mut c_snapshots = Vec::new();
    for name in ["fd6_format_table.c", "fd6_layout.c", "freedreno_layout.c"] {
        let p = fdl_dir.join(name);
        let bytes = fs::read(&p).map_err(|e| format!("read {}: {e}", p.display()))?;
        c_snapshots.push((p, bytes));
    }

    let meson_path = fdl_dir.join("meson.build");
    let meson_orig = fs::read_to_string(&meson_path)
        .map_err(|e| format!("read {}: {e}", meson_path.display()))?;
    let meson_patched = patch_meson_build(&meson_orig)
        .map_err(|e| format!("{}: {e}", meson_path.display()))?;

    let obj = build_rust_object(workdir, ndk_bin, repo)?;
    let obj_bytes = fs::read(&obj).map_err(|e| format!("read {}: {e}", obj.display()))?;
    if !contains_subslice(&obj_bytes, RUST_FDL_MARKER) {
        return Err(format!("маркер {:?} не найден в {}", RUST_FDL_MARKER, obj.display()));
    }

    let prebuilt = fdl_dir.join("fdl_rs_prebuilt.o");
    fs::copy(&obj, &prebuilt).map_err(|e| format!("copy .o -> {}: {e}", prebuilt.display()))?;
    fs::write(&meson_path, &meson_patched)
        .map_err(|e| format!("write {}: {e}", meson_path.display()))?;

    for (p, orig_bytes) in &c_snapshots {
        let now = fs::read(p).map_err(|e| format!("re-read {}: {e}", p.display()))?;
        if &now != orig_bytes {
            return Err(format!("исходный C-файл {} изменился — это запрещено", p.display()));
        }
    }

    println!(
        "rust-fdl: {} подключён в libfreedreno_layout вместо 3 C-файлов (исходники C не изменены); ABI _Static_assert будет проверен после meson setup",
        prebuilt.display()
    );
    Ok(())
}

/// Pure transformation of `src/freedreno/fdl/meson.build`.
fn patch_meson_build(meson_orig: &str) -> Result<String, String> {
    if meson_orig.contains("fdl_rs_prebuilt.o") || meson_orig.contains("_fdl_rs_obj") {
        return Err("meson.build уже содержит _fdl_rs_obj — повторный патч запрещён".into());
    }
    for line in FDL_C_LINES {
        let n = meson_orig.matches(line).count();
        if n != 1 {
            return Err(format!(
                "ожидалась ровно одна строка `{}` в src/freedreno/fdl/meson.build (найдено {n}) — upstream изменился, останавливаемся",
                line.trim()
            ));
        }
    }

    let mut meson = meson_orig.to_string();
    for line in FDL_C_LINES {
        meson = meson.replacen(line, "", 1);
    }

    if meson.contains("'fd6_format_table.c'")
        || meson.contains("'fd6_layout.c'")
        || meson.contains("'freedreno_layout.c'")
    {
        return Err("после удаления остались ссылки на C-файлы FDL в meson.build".into());
    }
    for kept in ["'fd5_layout.c'", "'freedreno_lrz_layout.c'", "'fd6_tiled_memcpy.cc'", "'fd6_view.cc'"] {
        if !meson.contains(kept) {
            return Err(format!("в meson.build пропал ожидаемый источник {kept} — отказ"));
        }
    }

    let fd5_anchor = "    'fd5_layout.c',\n";
    if meson.matches(fd5_anchor).count() != 1 {
        return Err(format!("якорь `{fd5_anchor}` не найден или не уникален"));
    }
    meson = meson.replacen(fd5_anchor, "    'fd5_layout.c',\n    _fdl_rs_obj,\n", 1);

    let lib_anchor = "libfreedreno_layout = static_library(";
    if meson.matches(lib_anchor).count() != 1 {
        return Err(format!("якорь `{lib_anchor}` не найден или не уникален"));
    }
    let ct_block = "_fdl_rs_obj = custom_target(\n  'fdl_rs_obj',\n  input : files('fdl_rs_prebuilt.o'),\n  output : 'fdl_rs.o',\n  command : [find_program('cp'), '@INPUT@', '@OUTPUT@'],\n  build_by_default : true,\n)\n\n";
    meson = meson.replacen(lib_anchor, &format!("{ct_block}{lib_anchor}"), 1);

    Ok(meson)
}

// ---------------- post-meson ABI check ----------------

pub fn verify_abi_after_meson(workdir: &Path, mesa_dir: &Path, ndk_bin: &Path) -> Result<(), String> {
    if !enabled() {
        return Ok(());
    }
    println!("rust-fdl: проверяем ABI (_Static_assert) через NDK clang после meson setup...");

    let workdir_abs = workdir.canonicalize().map_err(|e| format!("canonicalize {}: {e}", workdir.display()))?;
    let workdir = workdir_abs.as_path();
    let mesa_dir_abs = mesa_dir.canonicalize().map_err(|e| format!("canonicalize {}: {e}", mesa_dir.display()))?;
    let mesa_dir = mesa_dir_abs.as_path();

    let build_dir = mesa_dir.join("build-android-aarch64");
    let cc_path = build_dir.join("compile_commands.json");
    let cc_text = fs::read_to_string(&cc_path)
        .map_err(|e| format!("read {}: {e}", cc_path.display()))?;

    let entry = extract_cc_entry(&cc_text, &["fd5_layout.c"])
        .or_else(|_| extract_cc_entry(&cc_text, &["freedreno_lrz_layout.c"]))
        .map_err(|e| format!("поиск C-юнита libfreedreno_layout в {}: {e}", cc_path.display()))?;

    if entry.args.is_empty() {
        return Err("compile_commands.json: пустой список arguments".into());
    }

    // Materialize meson generated headers (u_format_gen.h, *.xml.h) by building
    // just this one existing C object with ninja before running our check.
    let obj_arg = entry.obj_output.as_deref().ok_or_else(|| {
        "compile_commands.json: не найден -o (или output) для fd5_layout.c".to_string()
    })?;
    let ninja_target = ninja_target_from_obj(&build_dir, obj_arg);
    let path_env = format!(
        "{}:{}:{}",
        workdir.join("bin").display(),
        ndk_bin.display(),
        env::var("PATH").unwrap_or_default()
    );
    let mut ninja = Command::new("ninja");
    ninja.arg("-C").arg(&build_dir).arg(&ninja_target).env("PATH", &path_env);
    run_capture(&mut ninja, &format!("ninja генерация заголовков ({ninja_target})"))?;

    let clang = {
        let first = PathBuf::from(&entry.args[0]);
        if first.is_file() {
            first
        } else {
            find_clang(ndk_bin)?.1
        }
    };

    let abi_c = workdir.join("rust-fdl-abi-check.c");
    fs::write(&abi_c, ABI_CHECK_SOURCE).map_err(|e| format!("write {}: {e}", abi_c.display()))?;

    let filtered = filter_compile_args(&entry.args[1..], &entry.file);
    let mut cmd = Command::new(&clang);
    cmd.arg("-fsyntax-only")
        .arg("-D__ANDROID__")
        .arg("-Wno-error")
        .args(&filtered)
        .arg("-std=gnu11");

    // Extra include fallbacks (source + build dirs for generated headers).
    for rel in [
        "",
        "src",
        "include",
        "include/android_stub",
        "include/drm-uapi",
        "src/util",
        "src/util/format",
        "src/freedreno",
        "src/freedreno/fdl",
        "src/freedreno/common",
        "src/freedreno/registers",
        "src/freedreno/registers/adreno",
    ] {
        let s_dir = if rel.is_empty() { mesa_dir.to_path_buf() } else { mesa_dir.join(rel) };
        let b_dir = if rel.is_empty() { build_dir.to_path_buf() } else { build_dir.join(rel) };
        cmd.arg("-I").arg(&s_dir);
        cmd.arg("-I").arg(&b_dir);
    }
    cmd.arg(&abi_c);
    if !entry.directory.is_empty() && Path::new(&entry.directory).is_dir() {
        cmd.current_dir(&entry.directory);
    } else {
        cmd.current_dir(&build_dir);
    }
    cmd.env("PATH", &path_env);

    run_capture(&mut cmd, "NDK clang FDL ABI _Static_assert")?;
    println!("rust-fdl: ABI _Static_assert (16 функций, структуры, битфилды, константы) проверены NDK clang");
    Ok(())
}

fn ninja_target_from_obj(build_dir: &Path, obj_arg: &str) -> String {
    let p = Path::new(obj_arg);
    if p.is_absolute() {
        if let Ok(rel) = p.strip_prefix(build_dir) {
            return rel.to_string_lossy().replace('\\', "/");
        }
        return obj_arg.replace('\\', "/");
    }
    obj_arg.trim_start_matches("./").replace('\\', "/")
}

fn filter_compile_args(args: &[String], source_file: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        let s = args[i].as_str();
        if matches!(s, "-c" | "-o" | "-MF" | "-MT" | "-MQ" | "--serialize-diagnostics") {
            i += 2;
            continue;
        }
        if matches!(s, "-MD" | "-MMD")
            || s.starts_with("-Werror")
            || s.starts_with("-fdiagnostics-color")
            || s.starts_with("-fcolor-diagnostics")
            || s.starts_with("-fmodules")
            || s.starts_with("-ffile-prefix-map")
        {
            i += 1;
            continue;
        }
        if s.ends_with(".c") || s.ends_with(".o") || s.ends_with(".cc") || (!source_file.is_empty() && s == source_file) {
            i += 1;
            continue;
        }
        out.push(args[i].clone());
        i += 1;
    }
    out
}

struct CcEntry {
    file: String,
    directory: String,
    args: Vec<String>,
    obj_output: Option<String>,
}

fn extract_cc_entry(text: &str, basenames: &[&str]) -> Result<CcEntry, String> {
    let root = parse_json(text)?;
    let arr = match root {
        Json::Arr(a) => a,
        _ => return Err("compile_commands.json не является JSON-массивом".into()),
    };
    for name in basenames {
        for item in &arr {
            if let Json::Obj(fields) = item {
                let get_str = |key: &str| -> String {
                    fields.iter().find(|(k, _)| k == key).and_then(|(_, v)| match v {
                        Json::Str(s) => Some(s.clone()),
                        _ => None,
                    }).unwrap_or_default()
                };
                let file = get_str("file");
                let matches_name = file == *name || file.ends_with(&format!("/{name}"));
                if !matches_name {
                    continue;
                }
                let args = match fields.iter().find(|(k, _)| k == "arguments").map(|(_, v)| v) {
                    Some(Json::Arr(a)) => {
                        let mut v = Vec::new();
                        for x in a {
                            if let Json::Str(s) = x { v.push(s.clone()); }
                        }
                        v
                    }
                    _ => {
                        let cmd = get_str("command");
                        if cmd.is_empty() { Vec::new() } else { split_shell_words(&cmd)? }
                    }
                };
                let directory = get_str("directory");
                let mut obj_output = match get_str("output") {
                    s if !s.is_empty() => Some(s),
                    _ => None,
                };
                if obj_output.is_none() {
                    let mut i = 0;
                    while i + 1 < args.len() {
                        if args[i] == "-o" {
                            obj_output = Some(args[i + 1].clone());
                            break;
                        }
                        i += 1;
                    }
                }
                return Ok(CcEntry { file, directory, args, obj_output });
            }
        }
    }
    Err(format!("не найден ни один из {:?}", basenames))
}

fn split_shell_words(s: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut has_cur = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {
                if has_cur {
                    out.push(std::mem::take(&mut cur));
                    has_cur = false;
                }
            }
            '\'' => {
                has_cur = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(ch) => cur.push(ch),
                        None => return Err("незакрытая одинарная кавычка в command".into()),
                    }
                }
            }
            '"' => {
                has_cur = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => {
                            match chars.next() {
                                Some(ch) => cur.push(ch),
                                None => return Err("обрыв после \\ в command".into()),
                            }
                        }
                        Some(ch) => cur.push(ch),
                        None => return Err("незакрытая двойная кавычка в command".into()),
                    }
                }
            }
            '\\' => {
                has_cur = true;
                match chars.next() {
                    Some(ch) => cur.push(ch),
                    None => return Err("обрыв после \\ в command".into()),
                }
            }
            other => {
                has_cur = true;
                cur.push(other);
            }
        }
    }
    if has_cur {
        out.push(cur);
    }
    Ok(out)
}

// Minimal dependency-free JSON parser (sufficient for compile_commands.json).
#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool,
    Num,
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

struct JsonParser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> JsonParser<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\r' | b'\n') {
            self.i += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    fn expect(&mut self, c: u8) -> Result<(), String> {
        self.ws();
        if self.peek() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            Err(format!("JSON: ожидался '{}' на позиции {}", c as char, self.i))
        }
    }

    fn parse_str(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        while self.i < self.b.len() {
            let b = self.b[self.i];
            self.i += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    if self.i >= self.b.len() {
                        return Err("JSON: обрыв в escape последовательности".into());
                    }
                    let e = self.b[self.i];
                    self.i += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let cp = self.read_hex4()?;
                            if (0xD800..=0xDBFF).contains(&cp) {
                                // Surrogate pair
                                if self.i + 1 < self.b.len() && self.b[self.i] == b'\\' && self.b[self.i + 1] == b'u' {
                                    self.i += 2;
                                    let low = self.read_hex4()?;
                                    if (0xDC00..=0xDFFF).contains(&low) {
                                        let c = 0x10000 + ((cp - 0xD800) << 10) + (low - 0xDC00);
                                        out.push(char::from_u32(c).unwrap_or('\u{FFFD}'));
                                    } else {
                                        out.push('\u{FFFD}');
                                        out.push(char::from_u32(low).unwrap_or('\u{FFFD}'));
                                    }
                                } else {
                                    out.push('\u{FFFD}');
                                }
                            } else {
                                out.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
                            }
                        }
                        _ => return Err(format!("JSON: неизвестный escape \\{}", e as char)),
                    }
                }
                _ => {
                    // Rewind 1 byte and consume a UTF-8 codepoint slice.
                    self.i -= 1;
                    let start = self.i;
                    let first = self.b[start];
                    let len = if first < 0x80 { 1 } else if first < 0xE0 { 2 } else if first < 0xF0 { 3 } else { 4 };
                    if start + len > self.b.len() {
                        return Err("JSON: обрыв UTF-8 в строке".into());
                    }
                    let slice = &self.b[start..start + len];
                    out.push_str(std::str::from_utf8(slice).map_err(|_| "JSON: невалидный UTF-8".to_string())?);
                    self.i += len;
                }
            }
        }
        Err("JSON: незакрытая строка".into())
    }

    fn read_hex4(&mut self) -> Result<u32, String> {
        if self.i + 4 > self.b.len() {
            return Err("JSON: короткий \\uXXXX".into());
        }
        let s = std::str::from_utf8(&self.b[self.i..self.i + 4]).map_err(|_| "JSON: плохой hex".to_string())?;
        let v = u32::from_str_radix(s, 16).map_err(|_| format!("JSON: невалидный hex {s}"))?;
        self.i += 4;
        Ok(v)
    }

    fn skip_literal(&mut self) -> Result<(), String> {
        let start = self.i;
        while self.i < self.b.len() {
            let c = self.b[self.i];
            if matches!(c, b',' | b']' | b'}' | b' ' | b'\t' | b'\r' | b'\n') {
                break;
            }
            self.i += 1;
        }
        if self.i == start {
            return Err(format!("JSON: неожиданный токен на {}", self.i));
        }
        Ok(())
    }

    fn value(&mut self) -> Result<Json, String> {
        self.ws();
        match self.peek() {
            Some(b'"') => Ok(Json::Str(self.parse_str()?)),
            Some(b'[') => {
                self.i += 1;
                let mut arr = Vec::new();
                self.ws();
                if self.peek() == Some(b']') {
                    self.i += 1;
                    return Ok(Json::Arr(arr));
                }
                loop {
                    arr.push(self.value()?);
                    self.ws();
                    match self.peek() {
                        Some(b',') => { self.i += 1; }
                        Some(b']') => { self.i += 1; return Ok(Json::Arr(arr)); }
                        _ => return Err(format!("JSON: ожидалась ',' или ']' на {}", self.i)),
                    }
                }
            }
            Some(b'{') => {
                self.i += 1;
                let mut obj = Vec::new();
                self.ws();
                if self.peek() == Some(b'}') {
                    self.i += 1;
                    return Ok(Json::Obj(obj));
                }
                loop {
                    let key = self.parse_str()?;
                    self.expect(b':')?;
                    let val = self.value()?;
                    obj.push((key, val));
                    self.ws();
                    match self.peek() {
                        Some(b',') => { self.i += 1; }
                        Some(b'}') => { self.i += 1; return Ok(Json::Obj(obj)); }
                        _ => return Err(format!("JSON: ожидалась ',' или '}}' на {}", self.i)),
                    }
                }
            }
            Some(b'n') => { self.skip_literal()?; Ok(Json::Null) }
            Some(b't') | Some(b'f') => { self.skip_literal()?; Ok(Json::Bool) }
            Some(_) => { self.skip_literal()?; Ok(Json::Num) }
            None => Err("JSON: неожиданный конец входа".into()),
        }
    }
}

fn parse_json(text: &str) -> Result<Json, String> {
    let mut p = JsonParser { b: text.as_bytes(), i: 0 };
    let v = p.value()?;
    p.ws();
    if p.i != p.b.len() {
        return Err(format!("JSON: лишние данные после значения на {}", p.i));
    }
    Ok(v)
}

const ABI_CHECK_SOURCE: &str = r#"#include <stddef.h>
#include <stdint.h>
#include <limits.h>

#include "freedreno_layout.h"
#include "fd6_format_table.h"

_Static_assert(__BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__, "little endian required");
_Static_assert(CHAR_BIT == 8, "8-bit bytes");

/* fdl_slice / fdl_explicit_layout / fdl_image_params */
_Static_assert(sizeof(struct fdl_slice) == 8, "fdl_slice size");
_Static_assert(offsetof(struct fdl_slice, offset) == 0, "fdl_slice.offset");
_Static_assert(offsetof(struct fdl_slice, size0) == 4, "fdl_slice.size0");

_Static_assert(sizeof(struct fdl_explicit_layout) == 8, "fdl_explicit_layout size");
_Static_assert(offsetof(struct fdl_explicit_layout, offset) == 0, "explicit.offset");
_Static_assert(offsetof(struct fdl_explicit_layout, pitch) == 4, "explicit.pitch");

_Static_assert(sizeof(struct fdl_image_params) == 44, "fdl_image_params size");
_Static_assert(offsetof(struct fdl_image_params, format) == 0, "params.format");
_Static_assert(offsetof(struct fdl_image_params, nr_samples) == 4, "params.nr_samples");
_Static_assert(offsetof(struct fdl_image_params, width0) == 8, "params.width0");
_Static_assert(offsetof(struct fdl_image_params, height0) == 12, "params.height0");
_Static_assert(offsetof(struct fdl_image_params, depth0) == 16, "params.depth0");
_Static_assert(offsetof(struct fdl_image_params, mip_levels) == 20, "params.mip_levels");
_Static_assert(offsetof(struct fdl_image_params, array_size) == 24, "params.array_size");
_Static_assert(offsetof(struct fdl_image_params, tile_mode) == 28, "params.tile_mode");
_Static_assert(offsetof(struct fdl_image_params, ubwc) == 32, "params.ubwc");
_Static_assert(offsetof(struct fdl_image_params, force_ubwc) == 33, "params.force_ubwc");
_Static_assert(offsetof(struct fdl_image_params, is_3d) == 34, "params.is_3d");
_Static_assert(offsetof(struct fdl_image_params, is_mutable) == 35, "params.is_mutable");
_Static_assert(offsetof(struct fdl_image_params, sparse) == 36, "params.sparse");
_Static_assert(offsetof(struct fdl_image_params, force_disable_linear_fallback) == 37, "params.force_disable_linear_fallback");
_Static_assert(offsetof(struct fdl_image_params, plane) == 40, "params.plane");
_Static_assert(sizeof(((struct fdl_image_params *)0)->ubwc) == 1, "params bool size");

/* fdl_layout: 328 bytes. Bitfields ubwc/layer_first/tile_all/is_mutable/tile_mode
 * occupy byte 264 (between ubwc_layer_size at 256+8 and cpp at 265), LSB-first.
 */
_Static_assert(FDL_MAX_MIP_LEVELS == 15, "FDL_MAX_MIP_LEVELS");
_Static_assert(sizeof(struct fdl_layout) == 328, "fdl_layout size");
_Static_assert(offsetof(struct fdl_layout, slices) == 0, "layout.slices");
_Static_assert(offsetof(struct fdl_layout, ubwc_slices) == 120, "layout.ubwc_slices");
_Static_assert(sizeof(((struct fdl_layout *)0)->slices) == 120, "slices array bytes");
_Static_assert(offsetof(struct fdl_layout, pitch0) == 240, "layout.pitch0");
_Static_assert(offsetof(struct fdl_layout, ubwc_width0) == 244, "layout.ubwc_width0");
_Static_assert(offsetof(struct fdl_layout, layer_size) == 248, "layout.layer_size");
_Static_assert(offsetof(struct fdl_layout, ubwc_layer_size) == 256, "layout.ubwc_layer_size");
_Static_assert(sizeof(((struct fdl_layout *)0)->ubwc_layer_size) == 8, "layer_size u64");
_Static_assert(offsetof(struct fdl_layout, cpp) == 265, "layout.cpp (flags byte at 264)");
_Static_assert(offsetof(struct fdl_layout, cpp_shift) == 266, "layout.cpp_shift");
_Static_assert(offsetof(struct fdl_layout, linear_fallback_threshold_texels) == 268, "layout.linear_fallback_threshold_texels");
_Static_assert(offsetof(struct fdl_layout, width0) == 272, "layout.width0");
_Static_assert(offsetof(struct fdl_layout, height0) == 276, "layout.height0");
_Static_assert(offsetof(struct fdl_layout, depth0) == 280, "layout.depth0");
_Static_assert(offsetof(struct fdl_layout, mip_levels) == 284, "layout.mip_levels");
_Static_assert(offsetof(struct fdl_layout, nr_samples) == 288, "layout.nr_samples");
_Static_assert(offsetof(struct fdl_layout, mip_tail_first_lod) == 292, "layout.mip_tail_first_lod");
_Static_assert(offsetof(struct fdl_layout, format) == 296, "layout.format");
_Static_assert(offsetof(struct fdl_layout, size) == 304, "layout.size");
_Static_assert(offsetof(struct fdl_layout, base_align) == 312, "layout.base_align");
_Static_assert(offsetof(struct fdl_layout, pitchalign) == 316, "layout.pitchalign");
_Static_assert(offsetof(struct fdl_layout, plane) == 320, "layout.plane");

/* fd_dev_info */
_Static_assert(offsetof(struct fd_dev_info, chip) == 0, "fd_dev_info.chip");
_Static_assert(sizeof(((struct fd_dev_info *)0)->chip) == 1, "chip u8");
_Static_assert(offsetof(struct fd_dev_info, props.has_astc_hdr) == 703, "props.has_astc_hdr");
_Static_assert(offsetof(struct fd_dev_info, props.has_ubwc_linear_mipmap_fallback) == 712, "props.has_ubwc_linear_mipmap_fallback");
_Static_assert(offsetof(struct fd_dev_info, props.supports_linear_mipmap_threshold_in_blocks) == 713, "props.supports_linear_mipmap_threshold_in_blocks");
_Static_assert(offsetof(struct fd_dev_info, props.is_a702) == 717, "props.is_a702");

/* util_format_description */
_Static_assert(sizeof(struct util_format_description) == 80, "util_format_description size");
_Static_assert(offsetof(struct util_format_description, name) == 8, "desc.name");
_Static_assert(offsetof(struct util_format_description, block.width) == 24, "desc.block.width");
_Static_assert(offsetof(struct util_format_description, block.height) == 28, "desc.block.height");
_Static_assert(offsetof(struct util_format_description, block.bits) == 36, "desc.block.bits");
_Static_assert(offsetof(struct util_format_description, layout) == 40, "desc.layout");
_Static_assert(offsetof(struct util_format_description, channel) == 48, "desc.channel (nr_channels bitfield in u32 at offset 44)");
_Static_assert(offsetof(struct util_format_description, swizzle) == 64, "desc.swizzle");
_Static_assert(sizeof(((struct util_format_description *)0)->swizzle) == 4, "desc.swizzle[4]");
_Static_assert(PIPE_SWIZZLE_X == 0 && PIPE_SWIZZLE_Y == 1 && PIPE_SWIZZLE_Z == 2 && PIPE_SWIZZLE_W == 3, "PIPE_SWIZZLE XYZW order");
_Static_assert(offsetof(struct util_format_description, colorspace) == 68, "desc.colorspace");

/* util_format_layout / colorspace / swizzle */
_Static_assert(UTIL_FORMAT_LAYOUT_PLAIN == 0, "LAYOUT_PLAIN");
_Static_assert(UTIL_FORMAT_LAYOUT_SUBSAMPLED == 1, "LAYOUT_SUBSAMPLED");
_Static_assert(UTIL_FORMAT_LAYOUT_S3TC == 2, "LAYOUT_S3TC");
_Static_assert(UTIL_FORMAT_LAYOUT_RGTC == 3, "LAYOUT_RGTC");
_Static_assert(UTIL_FORMAT_LAYOUT_ETC == 4, "LAYOUT_ETC");
_Static_assert(UTIL_FORMAT_LAYOUT_BPTC == 5, "LAYOUT_BPTC");
_Static_assert(UTIL_FORMAT_LAYOUT_ASTC == 6, "LAYOUT_ASTC");
_Static_assert(UTIL_FORMAT_LAYOUT_ATC == 7, "LAYOUT_ATC");
_Static_assert(UTIL_FORMAT_LAYOUT_PLANAR2 == 8, "LAYOUT_PLANAR2");
_Static_assert(UTIL_FORMAT_LAYOUT_PLANAR3 == 9, "LAYOUT_PLANAR3");
_Static_assert(UTIL_FORMAT_COLORSPACE_ZS == 3, "COLORSPACE_ZS");
_Static_assert(PIPE_SWIZZLE_NONE == 6, "SWIZZLE_NONE");

/* pipe_format constants used in lib.rs */
_Static_assert(PIPE_FORMAT_COUNT == 481, "PIPE_FORMAT_COUNT");
_Static_assert(PIPE_FORMAT_NONE == 0, "FORMAT_NONE");
_Static_assert(PIPE_FORMAT_R8_UINT == 73, "R8_UINT");
_Static_assert(PIPE_FORMAT_Y8_UNORM == 136, "Y8_UNORM");
_Static_assert(PIPE_FORMAT_R9G9B9E5_FLOAT == 367, "R9G9B9E5_FLOAT");
_Static_assert(PIPE_FORMAT_Z16_UNORM == 269, "Z16_UNORM");
_Static_assert(PIPE_FORMAT_Z24X8_UNORM == 277, "Z24X8_UNORM");
_Static_assert(PIPE_FORMAT_Z24_UNORM_S8_UINT == 273, "Z24_UNORM_S8_UINT");
_Static_assert(PIPE_FORMAT_X8Z24_UNORM == 278, "X8Z24_UNORM");
_Static_assert(PIPE_FORMAT_S8_UINT_Z24_UNORM == 274, "S8_UINT_Z24_UNORM");
_Static_assert(PIPE_FORMAT_Z32_FLOAT == 272, "Z32_FLOAT");
_Static_assert(PIPE_FORMAT_Z32_FLOAT_S8X24_UINT == 280, "Z32_FLOAT_S8X24_UINT");
_Static_assert(PIPE_FORMAT_X24S8_UINT == 275, "X24S8_UINT");
_Static_assert(PIPE_FORMAT_A1R5G5B5_UNORM == 299, "A1R5G5B5_UNORM");
_Static_assert(PIPE_FORMAT_A1B5G5R5_UNORM == 301, "A1B5G5R5_UNORM");
_Static_assert(PIPE_FORMAT_ASTC_4x4_FLOAT == 225, "ASTC_4x4_FLOAT");
_Static_assert(PIPE_FORMAT_ASTC_5x4_FLOAT == 226, "ASTC_5x4_FLOAT");
_Static_assert(PIPE_FORMAT_ASTC_5x5_FLOAT == 227, "ASTC_5x5_FLOAT");
_Static_assert(PIPE_FORMAT_ASTC_6x5_FLOAT == 228, "ASTC_6x5_FLOAT");
_Static_assert(PIPE_FORMAT_ASTC_6x6_FLOAT == 229, "ASTC_6x6_FLOAT");
_Static_assert(PIPE_FORMAT_ASTC_8x5_FLOAT == 230, "ASTC_8x5_FLOAT");
_Static_assert(PIPE_FORMAT_ASTC_8x6_FLOAT == 231, "ASTC_8x6_FLOAT");
_Static_assert(PIPE_FORMAT_ASTC_8x8_FLOAT == 232, "ASTC_8x8_FLOAT");
_Static_assert(PIPE_FORMAT_ASTC_10x5_FLOAT == 233, "ASTC_10x5_FLOAT");
_Static_assert(PIPE_FORMAT_ASTC_10x6_FLOAT == 234, "ASTC_10x6_FLOAT");
_Static_assert(PIPE_FORMAT_ASTC_10x8_FLOAT == 235, "ASTC_10x8_FLOAT");
_Static_assert(PIPE_FORMAT_ASTC_10x10_FLOAT == 236, "ASTC_10x10_FLOAT");
_Static_assert(PIPE_FORMAT_ASTC_12x10_FLOAT == 237, "ASTC_12x10_FLOAT");
_Static_assert(PIPE_FORMAT_ASTC_12x12_FLOAT == 238, "ASTC_12x12_FLOAT");
_Static_assert(PIPE_FORMAT_BPTC_RGBA_UNORM == 197, "BPTC_RGBA_UNORM");
_Static_assert(PIPE_FORMAT_BPTC_RGB_FLOAT == 198, "BPTC_RGB_FLOAT");
_Static_assert(PIPE_FORMAT_BPTC_RGB_UFLOAT == 199, "BPTC_RGB_UFLOAT");
_Static_assert(PIPE_FORMAT_BPTC_SRGBA == 200, "BPTC_SRGBA");

/* a6xx / fdl enums & macros */
_Static_assert(TILE6_LINEAR == 0, "TILE6_LINEAR");
_Static_assert(FMT6_NONE == 255, "FMT6_NONE");
_Static_assert(FMT6_1_5_5_5_UNORM == 12, "FMT6_1_5_5_5_UNORM");
_Static_assert(FMT6_8_UNORM == 3, "FMT6_8_UNORM");
_Static_assert(DEPTH6_16 == 1, "DEPTH6_16");
_Static_assert(DEPTH6_24_8 == 2, "DEPTH6_24_8");
_Static_assert(DEPTH6_32 == 4, "DEPTH6_32");
_Static_assert(WZYX == 0, "WZYX");
_Static_assert(WXYZ == 1, "WXYZ");
_Static_assert(ZYXW == 2, "ZYXW");
_Static_assert(XYZW == 3, "XYZW");
_Static_assert(RGB_TILE_WIDTH_ALIGNMENT == 64, "RGB_TILE_WIDTH_ALIGNMENT");
_Static_assert(RGB_TILE_HEIGHT_ALIGNMENT == 16, "RGB_TILE_HEIGHT_ALIGNMENT");
_Static_assert(UBWC_PLANE_SIZE_ALIGNMENT == 4096, "UBWC_PLANE_SIZE_ALIGNMENT");
_Static_assert(FDL_LINEAR_FALLBACK_THRESHOLD == 16, "FDL_LINEAR_FALLBACK_THRESHOLD");
"#;

#[cfg(test)]
mod tests {
    use super::*;

    const REAL_FDL_MESON: &str = r#"# Copyright © 2018 Rob Clark
# SPDX-License-Identifier: MIT

libfreedreno_layout = static_library(
  'freedreno_layout',
  [
    'fd5_layout.c',
    'fd6_format_table.c',
    'fd6_layout.c',
    'fd6_tiled_memcpy.cc',
    'fd6_view.cc',
    'freedreno_layout.c',
    'freedreno_lrz_layout.c',
    freedreno_xml_header_files,
  ],
  include_directories : [inc_freedreno, inc_include, inc_src],
  c_args : [no_override_init_args, soong_compat_c_args],
  gnu_symbol_visibility : 'hidden',
  dependencies : [idep_nir_headers, idep_mesautil, idep_libfreedreno_common],
  build_by_default : false,
)

foreach major : ['5', '6']
  test(
    'fd' + major + '_layout',
    executable(
      'fd' + major + '_layout',
      [
        'fd_layout_test.c',
        'fd' + major + '_layout_test.c',
        freedreno_xml_header_files,
      ],
      link_with: libfreedreno_layout,
      dependencies : [idep_mesautil, idep_libfreedreno_common],
      include_directories: [
        inc_include,
        inc_src,
        inc_freedreno],
    ),
    suite : ['freedreno'],
  )
endforeach
"#;

    #[test]
    fn env_flag_only_accepts_exact_one() {
        assert!(env_value_enabled(Some("1")));
        assert!(!env_value_enabled(Some("0")));
        assert!(!env_value_enabled(Some("")));
        assert!(!env_value_enabled(Some("true")));
        assert!(!env_value_enabled(Some("yes")));
        assert!(!env_value_enabled(None));
    }

    #[test]
    fn patches_real_fdl_meson_build() {
        let out = patch_meson_build(REAL_FDL_MESON).expect("patch should succeed");
        assert!(!out.contains("'fd6_format_table.c'"));
        assert!(!out.contains("'fd6_layout.c'"));
        assert!(!out.contains("'freedreno_layout.c'"));

        // Remaining C/C++ sources and test targets untouched.
        assert!(out.contains("    'fd5_layout.c',\n    _fdl_rs_obj,\n"));
        assert!(out.contains("    'fd6_tiled_memcpy.cc',\n    'fd6_view.cc',\n"));
        assert!(out.contains("    'freedreno_lrz_layout.c',\n"));
        assert!(out.contains("foreach major : ['5', '6']"));
        assert!(out.contains("link_with: libfreedreno_layout,"));
        assert!(out.contains("suite : ['freedreno'],"));

        // custom_target declared before static_library uses it, no link_whole.
        let ct_pos = out.find("_fdl_rs_obj = custom_target(").unwrap();
        let lib_pos = out.find("libfreedreno_layout = static_library(").unwrap();
        assert!(ct_pos < lib_pos);
        assert!(out.contains("input : files('fdl_rs_prebuilt.o')"));
        assert!(out.contains("output : 'fdl_rs.o'"));
        assert!(out.contains("command : [find_program('cp'), '@INPUT@', '@OUTPUT@'],"));
        assert!(out.contains("build_by_default : true,"));
        assert!(!out.contains("link_whole"));
        assert!(!out.contains("whole-archive"));
    }

    #[test]
    fn rejects_missing_duplicate_or_already_patched_entries() {
        for line in FDL_C_LINES {
            let missing = REAL_FDL_MESON.replacen(line, "", 1);
            assert!(patch_meson_build(&missing).is_err(), "should reject missing {line}");
            let twice = REAL_FDL_MESON.replacen(line, &format!("{line}{line}"), 1);
            assert!(patch_meson_build(&twice).is_err(), "should reject duplicate {line}");
        }
        let already = patch_meson_build(REAL_FDL_MESON).unwrap();
        assert!(patch_meson_build(&already).is_err());
    }

    #[test]
    fn marker_and_symbols_lists_are_consistent() {
        assert_eq!(FDL_EXPORTED_SYMBOLS.len(), 16);
        assert_eq!(RUST_FDL_MARKER.len(), 18);
        assert!(contains_subslice(b"xx clarust-fdl-rs-v1\0 yy", RUST_FDL_MARKER));
        assert!(!contains_subslice(b"xx clarust-fdl-rs-v1EXTRA\0 yy", RUST_FDL_MARKER));
        assert!(!contains_subslice(b"clarust-fdl", RUST_FDL_MARKER));
    }

    fn with_fake_release_tree(rel_files: &[&str], check: impl FnOnce(Vec<PathBuf>)) {
        static NEXT_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let base = std::env::temp_dir().join(format!("clarust-fdl-test-{}-{}", std::process::id(), id));
        let _ = fs::remove_dir_all(&base);
        let release = base.join("release");
        for rel in rel_files {
            let p = release.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, b"fake").unwrap();
        }
        let mut found = Vec::new();
        collect_rust_objects(&release, &mut found).unwrap();
        found.sort();
        check(found);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn finds_fdl_object_in_both_cargo_layouts() {
        with_fake_release_tree(
            &[
                "build/freedreno-fdl-rs/abc/out/freedreno_fdl_rs-abc.o",
                "build/freedreno-fdl-rs/abc/out/libfreedreno_fdl_rs-abc.rlib",
                "deps/freedreno_fdl_rs-other.o",
                "deps/freedreno_fdl_rs-other.rlib",
                "incremental/freedreno_fdl_rs-junk/freedreno_fdl_rs-inc.o",
            ],
            |found| assert_eq!(found.len(), 2),
        );
        with_fake_release_tree(
            &["build/freedreno-fdl-rs/abc/out/freedreno_fdl_rs-abc.o"],
            |found| assert_eq!(found.len(), 1),
        );
    }

    #[test]
    fn json_and_filter_compile_args_work_on_meson_like_json() {
        let json_text = r#"[
          {
            "directory": "/work/mesa/build-android-aarch64",
            "command": "cc -c fd5_layout_test.c",
            "file": "/work/mesa/src/freedreno/fdl/fd5_layout_test.c",
            "output": "src/freedreno/fdl/libfreedreno_layout.a.p/fd5_layout_test.c.o"
          },
          {
            "directory": "/work/mesa/build-android-aarch64",
            "arguments": [
              "/work/ndk/bin/aarch64-linux-android36-clang",
              "-I../src/freedreno/fdl",
              "-I/work/mesa/build-android-aarch64/src/freedreno/registers/adreno",
              "-D_FILE_OFFSET_BITS=64",
              "-DPACKAGE_VERSION=\"27.0.0-devel\"",
              "-DNAME=\"hello\u0020world\"",
              "-Werror",
              "-Wno-error=gnu-empty-initializer",
              "-MD",
              "-MT", "foo.o",
              "-MF", "foo.d",
              "-std=c11",
              "-O3",
              "-c",
              "-o", "src/freedreno/fdl/libfreedreno_layout.a.p/fd5_layout.c.o",
              "../src/freedreno/fdl/fd5_layout.c"
            ],
            "file": "/work/mesa/src/freedreno/fdl/fd5_layout.c",
            "output": "src/freedreno/fdl/libfreedreno_layout.a.p/fd5_layout.c.o"
          }
        ]"#;
        let entry = extract_cc_entry(json_text, &["fd5_layout.c"]).unwrap();
        assert_eq!(entry.file, "/work/mesa/src/freedreno/fdl/fd5_layout.c");
        assert_eq!(entry.directory, "/work/mesa/build-android-aarch64");
        assert_eq!(entry.args[0], "/work/ndk/bin/aarch64-linux-android36-clang");
        assert_eq!(entry.obj_output.as_deref(), Some("src/freedreno/fdl/libfreedreno_layout.a.p/fd5_layout.c.o"));
        let filtered = filter_compile_args(&entry.args[1..], &entry.file);
        assert!(filtered.contains(&"-I../src/freedreno/fdl".to_string()));
        assert!(filtered.contains(&"-D_FILE_OFFSET_BITS=64".to_string()));
        assert!(filtered.contains(&"-DPACKAGE_VERSION=\"27.0.0-devel\"".to_string()));
        assert!(filtered.contains(&"-Wno-error=gnu-empty-initializer".to_string()));
        assert!(filtered.contains(&"-O3".to_string()));
        assert!(!filtered.iter().any(|s| s == "-c" || s == "-o" || s == "-Werror" || s == "-MD" || s == "-MT" || s == "-MF"));
        assert!(!filtered.iter().any(|s| s.ends_with(".c") || s.ends_with(".o")));
        assert!(filtered.contains(&"-DNAME=\"hello world\"".to_string()));

        // Fallback to command string when arguments is absent.
        let json2 = r#"[{
          "directory": "/b",
          "command": "clang -I/a -DFOO=\"a b\" -c -o x.o src.c",
          "file": "src.c"
        }]"#;
        let e2 = extract_cc_entry(json2, &["src.c"]).unwrap();
        assert_eq!(e2.args, vec!["clang", "-I/a", "-DFOO=a b", "-c", "-o", "x.o", "src.c"]);
        assert_eq!(e2.obj_output.as_deref(), Some("x.o"));

        // Test file basename never matches fd5_layout.c.
        assert!(extract_cc_entry(json_text, &["freedreno_lrz_layout.c"]).is_err());
    }

    #[test]
    fn ninja_target_strips_build_dir_prefix() {
        let b = Path::new("/work/mesa/build-android-aarch64");
        assert_eq!(
            ninja_target_from_obj(b, "/work/mesa/build-android-aarch64/src/freedreno/fdl/libfreedreno_layout.a.p/fd5_layout.c.o"),
            "src/freedreno/fdl/libfreedreno_layout.a.p/fd5_layout.c.o"
        );
        assert_eq!(ninja_target_from_obj(b, "./src/a.o"), "src/a.o");
        assert_eq!(ninja_target_from_obj(b, "src/a.o"), "src/a.o");
    }

    #[test]
    fn abi_source_has_core_asserts() {
        assert!(ABI_CHECK_SOURCE.contains("sizeof(struct fdl_layout) == 328"));
        assert!(ABI_CHECK_SOURCE.contains("offsetof(struct fd_dev_info, chip) == 0"));
        assert!(ABI_CHECK_SOURCE.contains("sizeof(struct util_format_description) == 80"));
        assert!(ABI_CHECK_SOURCE.contains("PIPE_FORMAT_COUNT == 481"));
    }
}
