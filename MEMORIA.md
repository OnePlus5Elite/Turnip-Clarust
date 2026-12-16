# Память проекта
- 2026-12-15: Сборка драйверов только через GitHub Actions (локально не собирать). Пушить всегда в `main`. Пакет называется Clarust-v.1.0; для Winlator имя библиотеки в ZIP/meta должно быть `vulkan.ad08xx.so` (a8xx/a8xx-patched), `vulkan.ad07xx.so` (a7xx), не `libvulkan_freedreno.so`.
- 2026-12-15: Добавлен Rust ICD shim `clarust-icd/` (cdylib, `vulkan_clarust`): экспортирует Vulkan entrypoints и dlopen'ит `libvulkan_freedreno.so` рядом. CI ставит Rust target `aarch64-linux-android` и кладёт shim как `vulkan.adXXxx.so` + рядом настоящий Turnip. Это Rust-обёртка, не полный порт Mesa.
- 2026-12-16: WinScaler падал на Rust-shim как entrypoint (WrapperEnv.apply); фикс: entrypoint снова Turnip `vulkan.adXXxx.so`, shim `libvulkan_clarust.so` остаётся в пакете как доп. файл.
- 2026-12-16: Python-патчи Mesa (`patches/**/*.py`) заменены на Rust-бинарник `clarust-patcher/` (вызывается из `build_turnip.sh`); Python всё ещё нужен для Meson/Mako.
