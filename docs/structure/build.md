# 빌드와 배포

> 분석 기준: v1.3.3 (커밋 31456fd). 스크립트를 읽기만 했고 돌려 보지 않았습니다.

```mermaid
flowchart TD
  sh["build.sh · build.bat"] --> menu["build/menu.sh<br/>대상 · 동작 고르기 (인자 없으면 한국어 메뉴)"]
  menu --> desk["build/desktop.sh"]
  desk --> mac["package-macos.sh<br/>universal · codesign · DMG"]
  desk --> port["cargo build + 미리보기 빌드<br/>→ notices.py → package-portable.py (zip · tar.gz)"]
  mob["mobile.sh · mobile.bat"] --> ios["build/ios.sh"]
  mob --> and["build/android.sh<br/>cargo → ELF 검사 → Gradle"]
  store["스토어용"] --> s1["macos-store.sh · ios-store.sh"]
  store --> s2["windows-store.ps1 → package-msix.py"]
  store --> s3["linux-flatpak.sh"]
  cargo["build/cargo.rs<br/>Cargo 빌드 스크립트"] -. 모든 cargo build 때 .-> desk
```

## 필요한 도구

공통: `rust-toolchain.toml` 의 Rust 1.99.1, Git, CMake, Perl, Python 3.9+, NASM(x64). CMake · NASM · Perl 은 libaom 같은 C 라이브러리를 같이 빌드하느라 필요합니다.

| 대상 | 도구 | 명령 |
|---|---|---|
| Windows | MSVC C++ Build Tools, Windows SDK, Git for Windows | `.\build.bat native --full` |
| macOS | Xcode Command Line Tools | `sh build.sh native --full` |
| macOS universal | 두 Rust 타깃 추가 | `sh build.sh macos-universal --full` |
| Linux | C/C++, pkg-config, XKB · Wayland · X11 · XCB · Vulkan 라이브러리 | `sh build.sh native --full` |
| iOS | Xcode, iOS 타깃 | `sh build/ios.sh --build-only` |
| Android | JDK 17, Gradle 8.11.1, SDK 36, NDK r28+ | `sh build/android.sh --build-only` |

결과물: 데스크톱 패키지 `target/package/`, DMG `target/dist/`, iOS 시뮬레이터 앱 `target/mobile/`, APK `target/android/gradle/app/outputs/apk/`.

## Cargo 빌드 스크립트가 하는 일

`build/cargo.rs` (`Cargo.toml` 의 `build = "build/cargo.rs"`)

| 대상 | 하는 일 |
|---|---|
| macOS | `src/platform/macos/*.m` 을 컴파일, AppKit · ImageIO · IOKit · Security 링크 |
| iOS | `src/platform/ios/*.m` 과 `apple/locale.m` 을 컴파일, UIKit · Photos · PhotosUI 링크 |
| Android | `src/platform/android/mobile.c` 컴파일 |
| Windows | 아이콘을 리소스로 만들어 exe 에 링크 |

## 패키징

| 배포 형태 | 스크립트 | 눈에 띄는 점 |
|---|---|---|
| macOS DMG | `package-macos.sh` | `lipo` 로 universal, ad-hoc 서명(공증 안 함), 디스크를 마운트하지 않고 DMG 를 만듦, 비공개 API 심벌 검사(`check-apple-apis.py`) |
| Mac App Store | `macos-store.sh` | 샌드박스 권한, 미리보기 확장 서명, `productbuild` |
| iOS | `ios.sh`, `ios-store.sh` | `xcodebuild` archive · export |
| Windows 포터블 | `package-portable.py` | zip, 미리보기 핸들러는 `register.ps1` 로 사용자 단위 등록 |
| Microsoft Store | `windows-store.ps1`, `package-msix.py` | MSIX, 파일 연결과 COM 미리보기 선언, 동적 CRT 링크 거부 |
| Linux 포터블 | `package-portable.py` | tar.gz, 썸네일러 `install.sh` |
| Flatpak | `linux-flatpak.sh` | 오프라인 빌드용으로 크레이트를 미리 받음, 권한은 wayland · x11 · ipc · dri |
| Android | `android.sh` | cdylib → ELF · 16KB 페이지 검사 → APK · AAB |

## CI (`.github/workflows/`)

네 워크플로 모두 **손으로 돌릴 때만**(`workflow_dispatch`) 돌고, 결과물을 아티팩트로 올리기만 합니다. 릴리스를 자동으로 내는 워크플로는 없습니다.

| 워크플로 | 하는 일 |
|---|---|
| `desktop-build.yml` | Windows x64 · Linux x64 · macOS universal: 번역 생성 파일 검사, 고지문 시험, `cargo test --release`, 패키지, 미리보기 스모크 시험. 선택으로 linux-arm64 · windows-gnu 크로스 빌드 |
| `android-build.yml` | 서명 없는 AAB 와 APK, ELF 정렬 · zipalign 검사, SHA256SUMS |
| `apple-build.yml` | 서명 없는 iOS archive, 시뮬레이터 빌드, macOS 샌드박스 후보 |
| `linux-release.yml` | Flatpak x86_64 · aarch64, SDK 안에서 시험 |

## 실행 환경

서버가 없는 앱이라 배포 주소나 환경 변수는 없습니다. Android 빌드만 `ANDROID_HOME` · `ANDROID_NDK_HOME` 을 요구합니다. Linux 에서 실행하려면 그래픽 세션, GPU 드라이버, 파일 창을 위한 포털 백엔드가 있어야 합니다.
