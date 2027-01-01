mod patches;
mod rust_fdl;
mod rust_gralloc;
mod verify;

use std::env;

use std::fs;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

fn log(msg: &str) {
    println!("\x1b[0;32m{}\x1b[0m", msg);
}
fn die(msg: &str) -> ! {
    eprintln!("\x1b[0;31m{}\x1b[0m", msg);
    std::process::exit(1);
}

fn run(cmd: &mut Command, what: &str) {
    let status = cmd.status().unwrap_or_else(|e| die(&format!("{what}: не удалось запустить: {e}")));
    if !status.success() {
        die(&format!("{what}: команда завершилась с ошибкой ({status})"));
    }
}

fn run_out(cmd: &mut Command, what: &str) -> String {
    let out = cmd.output().unwrap_or_else(|e| die(&format!("{what}: не удалось запустить: {e}")));
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        die(&format!("{what}: ошибка ({})\n{stderr}", out.status));
    }
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn which(name: &str) -> bool {
    Command::new("sh")
        .arg("-c")
        .arg(format!("command -v {} >/dev/null 2>&1", shell_escape(name)))
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn shell_escape(s: &str) -> String {
    // safe for simple command names
    s.chars().filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_' || *c == '.').collect()
}

fn repo_root() -> PathBuf {
    // binary is expected to be run from repo root or we use CWD; also allow REPO_ROOT env
    if let Ok(r) = env::var("REPO_ROOT") {
        return PathBuf::from(r);
    }
    env::current_dir().unwrap_or_else(|e| die(&format!("cwd: {e}")))
}

fn usage() -> ! {
    eprintln!(
        "Usage:\n  clarust-builder apply --repo <repo-root> --variant <a7xx|a7xx-oneui|a8xx|a8xx-patched|unified>\n  clarust-builder build [--variant <...>] [--repo <repo-root>]\n  clarust-builder fix-ndk --mesa <mesa-dir>\n  clarust-builder verify [--repo <repo-root>] [--variant <...>] [--workdir <dir>]"
    );
    std::process::exit(2);
}

fn arg_value(args: &[String], name: &str) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == name {
            return args.get(i + 1).cloned();
        }
        i += 1;
    }
    None
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        usage();
    }
    match args[1].as_str() {
        "apply" => cmd_apply(&args[2..]),
        "build" => cmd_build(&args[2..]),
        "fix-ndk" => cmd_fix_ndk(&args[2..]),
        "package" => cmd_package(&args[2..]),
        "verify" => cmd_verify(&args[2..]),
        _ => usage(),
    }
}

fn cmd_apply(args: &[String]) -> ExitCode {
    let repo = PathBuf::from(arg_value(args, "--repo").unwrap_or_else(|| ".".into()));
    let variant = arg_value(args, "--variant").unwrap_or_else(|| env::var("VARIANT").unwrap_or_else(|_| "a7xx".into()));
    let mesa = PathBuf::from(arg_value(args, "--mesa").unwrap_or_else(|| ".".into()));
    let old = env::current_dir().ok();
    env::set_var("CLARUST_REPO_ROOT", &repo);
    if mesa != PathBuf::from(".") { let _ = env::set_current_dir(&mesa); }
    let res = patches::proven::apply(&repo, &variant);
    if let Some(d) = old { let _ = env::set_current_dir(d); }
    if let Err(e) = res { die(&format!("apply: {e}")); }
    log(&format!("Патчи применены (variant={variant})"));
    ExitCode::SUCCESS
}
fn cmd_fix_ndk(args: &[String]) -> ExitCode {
    let mesa = PathBuf::from(arg_value(args, "--mesa").unwrap_or_else(|| ".".into()));
    if let Err(e) = patches::android_ndk::apply_android_ndk_fixes(&mesa) {
        die(&format!("fix-ndk: {e}"));
    }
    log("Android/NDK fixes применены");
    ExitCode::SUCCESS
}

fn cmd_package(args: &[String]) -> ExitCode {
    let repo = PathBuf::from(arg_value(args, "--repo").unwrap_or_else(|| ".".into()));
    let workdir = PathBuf::from(arg_value(args, "--workdir").unwrap_or_else(|| repo.join("turnip_workdir").to_string_lossy().into_owned()));
    let variant = arg_value(args, "--variant").unwrap_or_else(|| env::var("VARIANT").unwrap_or_else(|_| "a7xx".into()));
    let min_api: u32 = arg_value(args, "--min-api").and_then(|s| s.parse().ok()).unwrap_or(27);
    if let Err(e) = package_driver(&repo, &workdir, &variant, min_api) {
        die(&format!("package: {e}"));
    }
    if let Err(e) = verify::verify_package(&workdir, &variant) {
        die(&format!("verify: {e}"));
    }
    ExitCode::SUCCESS
}

fn cmd_verify(args: &[String]) -> ExitCode {
    let repo = PathBuf::from(arg_value(args, "--repo").unwrap_or_else(|| ".".into()));
    let workdir = PathBuf::from(arg_value(args, "--workdir").unwrap_or_else(|| repo.join("turnip_workdir").to_string_lossy().into_owned()));
    let variant = arg_value(args, "--variant").unwrap_or_else(|| env::var("VARIANT").unwrap_or_else(|_| "a7xx".into()));
    if let Err(e) = verify::verify_package(&workdir, &variant) {
        die(&format!("verify: {e}"));
    }
    log("Проверка пакета пройдена: entrypoint Turnip, shim — доп. файл");
    ExitCode::SUCCESS
}

fn cmd_build(args: &[String]) -> ExitCode {
    let repo = PathBuf::from(arg_value(args, "--repo").unwrap_or_else(|| repo_root().to_string_lossy().into_owned()));
    let variant = arg_value(args, "--variant").unwrap_or_else(|| env::var("VARIANT").unwrap_or_else(|_| "a7xx".into()));
    if let Err(e) = build(&repo, &variant) {
        die(&format!("build: {e}"));
    }
    ExitCode::SUCCESS
}

fn build(repo: &Path, variant: &str) -> Result<(), String> {
    validate_variant(variant)?;
    let workdir = repo.join("turnip_workdir");
    let install_dir = workdir.join("install");
    let ndkver = "android-ndk-r29";
    let ndk_bin = workdir.join(ndkver).join("toolchains/llvm/prebuilt/linux-x86_64/bin");
    let min_api: u32 = 27;

    // deps
    let deps = ["git","meson","ninja","unzip","curl","flex","bison","zip","glslangValidator","python3","cargo"];
    // python3 kept only? no longer needed for patches, but maybe not required; keep check loose by not requiring python3 except not needed.
    for dep in ["git","meson","ninja","unzip","curl","flex","bison","zip","glslangValidator","cargo"] {
        if !which(dep) {
            return Err(format!("Falta a dependência: {dep}"));
        }
    }
    let _ = deps;

    fs::create_dir_all(&workdir).map_err(|e| e.to_string())?;
    if !workdir.join(ndkver).exists() {
        log("Baixando Android NDK r29...");
        let zip_path = workdir.join(format!("{ndkver}-linux.zip"));
        run(Command::new("curl").args(["-fsSL", "https://dl.google.com/android/repository/android-ndk-r29-linux.zip", "-o"]).arg(&zip_path).current_dir(&workdir), "download ndk");
        run(Command::new("unzip").args(["-q"]).arg(&zip_path).arg("-d").arg(&workdir), "unzip ndk");
    }

    let mesa_dir = workdir.join("mesa");
    if mesa_dir.exists() { fs::remove_dir_all(&mesa_dir).map_err(|e| e.to_string())?; }
    fs::create_dir_all(&mesa_dir).map_err(|e| e.to_string())?;
    run(Command::new("git").args(["-C"]).arg(&mesa_dir).args(["init","-q"]), "git init");
    run(Command::new("git").args(["-C"]).arg(&mesa_dir).args(["remote","add","origin","https://gitlab.freedesktop.org/mesa/mesa.git"]), "git remote");
    let mesa_commit = env::var("MESA_COMMIT").unwrap_or_default();
    if !mesa_commit.is_empty() {
        log(&format!("Buscando Mesa fixado em {mesa_commit}..."));
        run(Command::new("git").args(["-C"]).arg(&mesa_dir).args(["fetch","-q","--depth=1","origin"]).arg(&mesa_commit), "git fetch commit");
    } else {
        log("Buscando Mesa main...");
        run(Command::new("git").args(["-C"]).arg(&mesa_dir).args(["fetch","-q","--depth=1","origin","refs/heads/main"]), "git fetch main");
    }
    run(Command::new("git").args(["-C"]).arg(&mesa_dir).args(["checkout","-q","--detach","FETCH_HEAD"]), "git checkout");

    // apply patches in mesa dir, using the verified clarust-patcher sequence
    let old_cwd = env::current_dir().map_err(|e| e.to_string())?;
    env::set_var("CLARUST_REPO_ROOT", repo);
    env::set_current_dir(&mesa_dir).map_err(|e| e.to_string())?;
    let apply_res = patches::proven::apply(repo, variant);
    env::set_current_dir(&old_cwd).map_err(|e| e.to_string())?;
    apply_res.map_err(|e| e.to_string())?;

    // ndk fixes
    env::set_current_dir(&mesa_dir).map_err(|e| e.to_string())?;
    patches::android_ndk::apply_android_ndk_fixes(&mesa_dir).map_err(|e| e.to_string())?;
    env::set_current_dir(&old_cwd).map_err(|e| e.to_string())?;

    // optional Rust AIMapper gralloc backend (AIMAPPER_RUST=1); default is C
    if rust_gralloc::enabled() {
        rust_gralloc::apply(repo, &workdir, &mesa_dir, &ndk_bin)?;
    }

    // optional Rust FDL backend (TURNIP_RUST_FDL=1); returns immediately at != "1"
    rust_fdl::apply(repo, &workdir, &mesa_dir, &ndk_bin)?;

    // build android
    build_android(&workdir, &install_dir, &ndk_bin, &mesa_dir)?;

    // build rust shim
    build_clarust_rust(repo, &workdir, &ndk_bin)?;

    // package
    env::set_current_dir(&mesa_dir).map_err(|e| e.to_string())?;
    let pkg_res = package_driver(repo, &workdir, variant, min_api);
    env::set_current_dir(&old_cwd).map_err(|e| e.to_string())?;
    pkg_res?;
    verify::verify_package(&workdir, variant).map_err(|e| e.to_string())
}

fn validate_variant(variant: &str) -> Result<(), String> {
    match variant {
        "a7xx"|"a7xx-oneui"|"a8xx"|"a8xx-patched"|"unified" => Ok(()),
        _ => Err(format!("VARIANT inválido: {variant}")),
    }
}

fn build_android(workdir: &Path, install_dir: &Path, ndk_bin: &Path, mesa_dir: &Path) -> Result<(), String> {
    // pick clang version
    let mut cver = 36u32;
    for v in [36u32, 35, 34] {
        let p = ndk_bin.join(format!("aarch64-linux-android{v}-clang"));
        if p.exists() { cver = v; break; }
        cver = v;
    }
    let clang = ndk_bin.join(format!("aarch64-linux-android{cver}-clang"));
    if !clang.exists() {
        return Err("Clang Android aarch64 não encontrado".into());
    }

    let bin_dir = workdir.join("bin");
    fs::create_dir_all(&bin_dir).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(bin_dir.join("cc"));
    let _ = fs::remove_file(bin_dir.join("c++"));
    std::os::unix::fs::symlink(ndk_bin.join("clang"), bin_dir.join("cc")).map_err(|e| e.to_string())?;
    std::os::unix::fs::symlink(ndk_bin.join("clang++"), bin_dir.join("c++")).map_err(|e| e.to_string())?;

    let ndk_str = ndk_bin.to_string_lossy();
    let path = format!("{}:{}:{}", bin_dir.to_string_lossy(), ndk_str, env::var("PATH").unwrap_or_default());
    let cflags = "-D__ANDROID__ -Wno-error -Wno-error=gnu-empty-initializer -Wno-gnu-empty-initializer -Wno-deprecated-declarations -Wno-incompatible-pointer-types-discards-qualifiers -Wno-incompatible-pointer-types";
    let cxxflags = cflags;

    let cross = format!(r#"[binaries]
ar = '{ndk}/llvm-ar'
c = ['{ndk}/aarch64-linux-android{cver}-clang']
cpp = ['{ndk}/aarch64-linux-android{cver}-clang++', '-fno-exceptions', '-fno-unwind-tables', '-fno-asynchronous-unwind-tables', '--start-no-unused-arguments', '-static-libstdc++', '--end-no-unused-arguments']
c_ld = '{ndk}/ld.lld'
cpp_ld = '{ndk}/ld.lld'
strip = '{ndk}/llvm-strip'
pkg-config = ['env', 'PKG_CONFIG_LIBDIR={ndk}/pkg-config', '/usr/bin/pkg-config']

[host_machine]
system = 'android'
cpu_family = 'aarch64'
cpu = 'armv8'
endian = 'little'
"#, ndk=ndk_str, cver=cver);

    let native = r#"[build_machine]
c = ['clang']
cpp = ['clang++']
ar = 'llvm-ar'
strip = 'llvm-strip'
c_ld = 'ld.lld'
cpp_ld = 'ld.lld'
system = 'linux'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
"#;

    let cross_path = mesa_dir.join("android-aarch64.txt");
    let native_path = mesa_dir.join("native.txt");
    fs::write(&cross_path, cross).map_err(|e| e.to_string())?;
    fs::write(&native_path, native).map_err(|e| e.to_string())?;

    let build_dir = mesa_dir.join("build-android-aarch64");
    if build_dir.exists() { fs::remove_dir_all(&build_dir).map_err(|e| e.to_string())?; }
    if install_dir.exists() { fs::remove_dir_all(install_dir).map_err(|e| e.to_string())?; }

    let mut cmd = Command::new("meson");
    cmd.args(["setup"]).arg(&build_dir)
        .arg("--cross-file").arg(&cross_path)
        .arg("--native-file").arg(&native_path)
        .arg("--prefix").arg(install_dir)
        .args(["--libdir","lib","-Dbuildtype=release","-Dstrip=true","-Dplatforms=android","-Dvideo-codecs=",
               "-Dplatform-sdk-version=36","-Dandroid-stub=true","-Dgallium-drivers=","-Dvulkan-drivers=freedreno",
               "-Dvulkan-beta=true","-Dfreedreno-kmds=kgsl","-Degl=disabled","-Dandroid-libbacktrace=disabled"])
        .current_dir(mesa_dir)
        .env("PATH", &path)
        .env("CC","clang").env("CXX","clang++").env("AR","llvm-ar").env("RANLIB","llvm-ranlib")
        .env("STRIP","llvm-strip").env("OBJDUMP","llvm-objdump").env("OBJCOPY","llvm-objcopy")
        .env("LDFLAGS","-fuse-ld=lld").env("CFLAGS", cflags).env("CXXFLAGS", cxxflags);
    run(&mut cmd, "meson setup");

    // Must run after meson setup (generated headers) and before ninja install.
    // No-op unless TURNIP_RUST_FDL=1.
    rust_fdl::verify_abi_after_meson(workdir, mesa_dir, ndk_bin)?;

    let mut ninja = Command::new("ninja");
    ninja.args(["-C"]).arg(&build_dir).arg("install")
        .current_dir(mesa_dir)
        .env("PATH", &path)
        .env("CC","clang").env("CXX","clang++").env("AR","llvm-ar").env("RANLIB","llvm-ranlib")
        .env("STRIP","llvm-strip").env("OBJDUMP","llvm-objdump").env("OBJCOPY","llvm-objcopy")
        .env("LDFLAGS","-fuse-ld=lld").env("CFLAGS", cflags).env("CXXFLAGS", cxxflags);
    run(&mut ninja, "ninja install");

    let so = install_dir.join("lib/libvulkan_freedreno.so");
    if !so.exists() {
        return Err("libvulkan_freedreno.so não foi gerada".into());
    }
    // export ANDROID_CLANG_VER for later steps
    env::set_var("ANDROID_CLANG_VER", cver.to_string());
    Ok(())
}

fn build_clarust_rust(repo: &Path, workdir: &Path, ndk_bin: &Path) -> Result<(), String> {
    log("Compilando shim Clarust (Rust)...");
    if !which("cargo") { return Err("Falta cargo (Rust toolchain)".into()); }
    let cargo_target = "aarch64-linux-android";
    let cver = env::var("ANDROID_CLANG_VER").unwrap_or_else(|_| "35".into());
    let linker = ndk_bin.join(format!("aarch64-linux-android{cver}-clang"));
    if !linker.exists() { return Err(format!("Linker Android não encontrado: {}", linker.display())); }

    let cargo_home = env::var("CARGO_HOME").unwrap_or_else(|_| workdir.join(".cargo-home").to_string_lossy().into_owned());
    let mut cmd = Command::new("cargo");
    cmd.args(["build","--release","--target",cargo_target])
        .current_dir(repo.join("clarust-icd"))
        .env("CARGO_HOME", &cargo_home)
        .env("CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER", &linker);
    run(&mut cmd, "cargo build clarust-icd");

    let built = repo.join("clarust-icd/target").join(cargo_target).join("release/libvulkan_clarust.so");
    if !built.exists() { return Err("libvulkan_clarust.so (Rust) não foi gerada".into()); }
    let out = workdir.join("install/lib/libvulkan_clarust.so");
    fs::create_dir_all(out.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::copy(&built, &out).map_err(|e| e.to_string())?;
    log(&format!("Rust shim: {}", built.display()));
    Ok(())
}

fn package_driver(repo: &Path, workdir: &Path, variant: &str, min_api: u32) -> Result<(), String> {
    let _ = repo;
    let mesa_sha = run_out(Command::new("git").args(["rev-parse","HEAD"]), "git rev-parse");
    let header = fs::read_to_string("include/vulkan/vulkan_core.h").map_err(|e| format!("read vulkan_core.h: {e}"))?;
    let mut header_version: Option<u32> = None;
    for line in header.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 3 && parts[0] == "#define" && parts[1] == "VK_HEADER_VERSION" {
            header_version = parts[2].parse().ok();
        }
    }
    let header_version = header_version.ok_or_else(|| "VK_HEADER_VERSION inválido".to_string())?;
    let (suffix, pretty, lib_name) = verify::package_identity(variant)?;
    let install_lib = workdir.join("install/lib");
    let pkg_dir = workdir.join("package");
    if pkg_dir.exists() { fs::remove_dir_all(&pkg_dir).map_err(|e| e.to_string())?; }
    fs::create_dir_all(&pkg_dir).map_err(|e| e.to_string())?;

    let shim = install_lib.join("libvulkan_clarust.so");
    let turnip = install_lib.join("libvulkan_freedreno.so");
    // WinScaler: the loader-facing library must be Turnip itself. The Rust ICD
    // shim is shipped only as an extra file; using it as entrypoint breaks
    // WrapperEnv.apply in some Winlator forks.
    fs::copy(&turnip, pkg_dir.join(lib_name)).map_err(|e| e.to_string())?;
    let mut files: Vec<String> = vec![lib_name.to_string()];
    if shim.exists() {
        fs::copy(&shim, pkg_dir.join("libvulkan_clarust.so")).map_err(|e| e.to_string())?;
        files.push("libvulkan_clarust.so".to_string());
    }
    files.push("meta.json".to_string());

    let meta = format!(
        "{{\n  \"schemaVersion\": 1,\n  \"name\": \"Clarust-v.1.0 {pretty}\",\n  \"description\": \"Mesa Turnip {mesa_sha} (+ Clarust Rust shim)\",\n  \"author\": \"StevenMXZ\",\n  \"packageVersion\": \"1\",\n  \"vendor\": \"Mesa\",\n  \"driverVersion\": \"Vulkan 1.4.{header_version}\",\n  \"minApi\": {min_api},\n  \"libraryName\": \"{lib_name}\"\n}}\n"
    );
    fs::write(pkg_dir.join("meta.json"), meta).map_err(|e| e.to_string())?;

    let archive = workdir.join(format!("Clarust-v.1.0_{}.zip", suffix));
    if archive.exists() { fs::remove_file(&archive).map_err(|e| e.to_string())?; }
    let mut zip_cmd = Command::new("zip");
    zip_cmd.args(["-9","-q"]).arg(&archive);
    for f in &files { zip_cmd.arg(f); }
    zip_cmd.current_dir(&pkg_dir);
    run(&mut zip_cmd, "zip package");
    run(Command::new("unzip").args(["-tq"]).arg(&archive), "unzip -t");
    log(&format!("Gerado: {}", archive.display()));
    Ok(())
}
