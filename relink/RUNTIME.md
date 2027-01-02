# Relink 原生桥接 / Native adapter

`progressive-sharpen` · `0.4` · GU 1.4.0 · Relink native ABI 17 / 992 bytes

从本目录执行。使用 Python 3.11+、Windows x64 MinGW Clang、Android NDK r27c 和匹配的 Relink SDK。设置 `RELINK_CC` 为 Clang 的实际路径，`RELINK_SDK` 指向包含 `runtime/mod_native.h` 的目录。将 NDK 放在 `.tools/android-ndk-r27c`。ARM 逻辑只作本地构建输入。安装时只用生成的 Runtime 模块及必要资源。

Run from this directory with Python 3.11+, Windows x64 MinGW Clang, NDK r27c in `.tools/android-ndk-r27c` and matching Relink headers. Set `RELINK_CC` to the compiler path and `RELINK_SDK` to the directory containing `runtime/mod_native.h`. ARM logic is a local intermediate. Only the Runtime module and required resources are used at runtime.

请预装 Rust nightly、rust-src、Cargo + pyelftools 和锁文件依赖。脚本在独立目录离线编译。

Install Rust nightly, rust-src, Cargo + pyelftools and the locked crates before the offline build.

```powershell
$sdk = $env:RELINK_SDK
$run = Join-Path $PWD ("02_build/latest/runs/build-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $run -ErrorAction Stop | Out-Null
New-Item -ItemType File -Path (Join-Path $run ".mhgu-task") -ErrorAction Stop | Out-Null
python -B 01_plugins/_shared/runtime_batch/mixed.py $run $sdk --sharpen
```

输出位于 `$run/Windows/runtime_mods` 和 `$run/Android/runtime_mods`。桥接使用宿主导出与 ARM 回调。最终游戏效果需在匹配的宿主上另行验证。

Outputs are in `$run/Windows/runtime_mods` and `$run/Android/runtime_mods`. The adapter needs matching host exports and ARM callbacks. Verify behavior in the intended host.
