# NABI View

A fast, local image viewer for Windows, macOS, Linux, iOS and Android. [Project site](https://lab.saro.me/app/nabi-view)

[MIT License](LICENSE) · [Third-party notices](THIRD_PARTY.md)

## Localized product names

Use the [official product names](locales/app-names.json) for the app, websites and store listings. Look up the supported locale code and fall back to English. The English name is **NABI View** and the Korean name is **나비 뷰**. Other locales transcribe the pronunciation of Korean *나비* and English *View*.

The list is generated from each locale catalog’s `app-name`. iPhone and iPad use `app-name-ios` for their app and store display name. When renaming the product, update the name and its mentions in the catalog, then run `python3 build/locales.py` to refresh the list and platform resources.

## Build

Run `rustup show` from the repo root. Install Git, CMake, Perl, Python 3.9+ and NASM for x64 builds.

| Platform | Tools | Command |
| --- | --- | --- |
| Windows | MSVC C++ Build Tools, Windows SDK, Git for Windows | `.\build.bat native --full` |
| macOS | Xcode Command Line Tools | `sh build.sh native --full` |
| Linux | C/C++, pkg-config, XKB, Wayland, X11, XCB and Vulkan libraries | `sh build.sh native --full` |
| iOS | Xcode, iOS support, `aarch64-apple-ios-sim` or `x86_64-apple-ios` | `sh build/ios.sh --build-only` |
| Android | JDK 17, Gradle 8.11.1, SDK 36, Build Tools 35, NDK r28+, `aarch64-linux-android` | `sh build/android.sh --build-only` |

Install Rust targets with `rustup target add`. Set `ANDROID_HOME` and `ANDROID_NDK_HOME` before building Android. For a Universal Mac build, add `aarch64-apple-darwin` and `x86_64-apple-darwin` and run `sh build.sh macos-universal --full`.

Desktop packages are in `target/package/`, DMGs in `target/dist/`, iOS simulator apps in `target/mobile/`, and Android APKs in `target/android/gradle/app/outputs/apk/`. Linux execution requires a graphical session, GPU drivers and a portal backend for file dialogs.

```sh
cargo run --locked --release
cargo test --locked --release
```

## Dependency regression tests

Run these checks before and after a Cargo update. The workspace suite includes
the preview extension and the patched text and GPU renderers. The Python tests
check the locked credits and platform features for all five operating systems.

```sh
cargo fetch --locked
cargo test --locked --release --workspace --lib --bins -- --test-threads=1
python3 build/test-notices.py
python3 build/notices.py
```
