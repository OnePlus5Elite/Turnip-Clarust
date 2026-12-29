# Clarust-v.1.0 (Turnip AdrenoTools for Android)

AdrenoTools package for A840, built with NDK r29 and KGSL.

Сборка идёт через GitHub Actions workflow **Build Turnip Android** (`.github/workflows/build_turnip.yml`), ветка `main`.
Локально драйвер не собирается: проверка только через Actions.

Команда сборки в CI:

```bash
cargo build --release --manifest-path clarust-builder/Cargo.toml
clarust-builder/target/release/clarust-builder build --repo . --variant <variant>
```

Варианты: `a7xx`, `a7xx-oneui`, `a8xx`, `a8xx-patched`, `unified`.
Готовый ZIP: `turnip_workdir/Clarust-v.1.0_<variant>.zip`.

Исходники Mesa в CI закреплены за проверенным коммитом (`MESA_COMMIT` в `.github/workflows/build_turnip.yml`, сейчас `3be3a5b074ded9af18d47c152ffccf92f831fa1c` — коммит релиза `Clarust-v.1.0`), чтобы сборку не ломал дрейф upstream `main`. Обновлять `MESA_COMMIT` можно только с проверкой всех 5 вариантов.

Что внутри:

- `clarust-builder/` — Rust-сборщик (скачивает NDK/Mesa, применяет патчи, собирает, упаковывает ZIP, проверяет пакет).
- `clarust-patcher/` — Rust-патчер исходников Mesa (используется билдром).
- `clarust-icd/` — небольшой Rust Vulkan ICD shim (`libvulkan_clarust.so`), лежит в ZIP как доп. файл.
- `patches/` — `.patch`-файлы для Mesa/Turnip.

Важно: loader-facing файл в ZIP — настоящий Turnip (`vulkan.adXXxx.so` / `vulkan.clarust.so` для unified), а не Rust-shim.

