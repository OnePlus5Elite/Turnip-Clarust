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
- `gralloc-aimapper-rs/` — Rust-порт AIMapper gralloc (`u_gralloc_aimapper`), `no_std`, линкуется внутрь самого драйвера.
- `patches/` — `.patch`-файлы для Mesa/Turnip. Эталонный `patches/android/aimapper/u_gralloc_aimapper.c` сохранён без изменений.

## Rust AIMapper gralloc (ветка `rust-gralloc`)

- Переключатель — переменная окружения `AIMAPPER_RUST`:
  - `AIMAPPER_RUST=1` — в драйвер Mesa вшивается Rust-модуль из `gralloc-aimapper-rs/`;
  - флаг не задан (или не равен `1`) — старая сборка с C-файлом `u_gralloc_aimapper.c`, как в `main`.
- Как линкуется: `cargo rustc --release --target aarch64-linux-android -- --emit=obj` собирает ровно один `.o` без рантайма Rust. Он подключается в `lib_mesa_u_gralloc.a` вместо `u_gralloc_aimapper.c` через правку `src/util/u_gralloc/meson.build` (`clarust-builder/src/rust_gralloc.rs`). В итоге код живёт прямо внутри `libvulkan_freedreno.so` (`vulkan.adXXxx.so` / `vulkan.clarust.so` в ZIP), а не лежит отдельной `.so` рядом.
- Перед сборкой NDK clang проверяет `_Static_assert` всех ABI-структур и констант по настоящим заголовкам Mesa.
- Проверка `verify.rs` при `AIMAPPER_RUST=1` ищет маркер `clarust-gralloc-aimapper-rs-v1` в stripped entrypoint внутри ZIP и в unstripped `libvulkan_freedreno.so`, а `llvm-nm` подтверждает определённый символ `u_gralloc_aimapper_create`.
- В ветке `rust-gralloc` CI (`build_turnip.yml`) ставит `AIMAPPER_RUST: "1"`, собирает все 5 вариантов и выкладывает тестовые ZIP в отдельные prerelease-теги `test-rust-gralloc-<variant>`. Основной релиз и тег `Clarust-v.1.0`, ветка `main` и `MESA_COMMIT` при этом не меняются.

Важно: loader-facing файл в ZIP — настоящий Turnip (`vulkan.adXXxx.so` / `vulkan.clarust.so` для unified), а не Rust-shim.

