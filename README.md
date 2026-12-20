# Clarust-v.1.0 (Turnip AdrenoTools for Android)

AdrenoTools package for A840, built with NDK r29 and KGSL.

Run **Build Turnip Android** in Actions (it uses `clarust-builder`); `bash build_turnip.sh` remains as the shell fallback.
The ZIP is written to `turnip_workdir/` as `Clarust-v.1.0_<variant>.zip`.

The build is orchestrated by the Rust CLI `clarust-builder`, which compiles in
the `clarust-patcher` source so the edits match the verified build:
`cargo build --release --manifest-path clarust-builder/Cargo.toml` and then
`clarust-builder/target/release/clarust-builder build --repo . --variant <variant>`.
`clarust-patcher` and `clarust-icd` remain Rust components inside the package.

