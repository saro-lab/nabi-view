# 플랫폼별 구성

> 분석 기준: v1.3.3 (커밋 31456fd). 코드를 읽기만 했습니다.

Rust 코드 하나가 다섯 OS 에서 돌고, OS 마다 다른 부분은 `src/platform` (Rust) → `src/platform/<os>/` (Objective-C · C) → `platforms/` (앱 껍데기) 세 층으로 나뉩니다.

```mermaid
flowchart TD
  subgraph common["공통"]
    V["ui · core · storage (Rust)"]
  end
  V --> P["src/platform/*.rs<br/>cfg 로 OS 별 구현"]
  P --> MAC["macos/*.m<br/>AppKit · ImageIO · Security"]
  P --> IOS["ios/*.m<br/>UIKit · Photos"]
  P --> AND["android/mobile.c<br/>JNI"]
  P --> WIN["windows 크레이트<br/>WIC · Shell · Registry"]
  P --> LIN["zbus · wayland-client<br/>D-Bus · Wayland"]
  AND --> JAVA["platforms/android<br/>MainActivity.java (NativeActivity)"]
  IOS --> XC["platforms/ios<br/>Xcode 프로젝트 (셸 단계만)"]
```

## OS 별로 다른 것

| 기능 | Windows | macOS | Linux | iOS | Android |
|---|---|---|---|---|---|
| 앱 형태 | exe (창 테두리 직접 그림) | .app, 창마다 인스턴스 하나 | 실행 파일, Flatpak | Rust 실행 파일을 .app 에 넣음 | NativeActivity + cdylib |
| HEIC · RAW | WIC | ImageIO | 지원 안 함 | ImageIO | ImageDecoder |
| 휴지통 | IFileOperation | trashItemAtURL | `trash` 크레이트 | Photos 삭제 · trashItemAtURL | 앱 보관 폴더로 옮김 (되돌리기용) |
| 파일 연결 | HKCU 레지스트리 + 설정 앱 열기 | NSWorkspace | .desktop 파일 + xdg-mime | — | — |
| 화면 꺼짐 방지 | SetThreadExecutionState | IOPMAssertion | D-Bus ScreenSaver.Inhibit | keepAwake | keepAwake |
| 파일 위치 보기 | SHOpenFolderAndSelectItems | open -R | D-Bus FileManager1 | — | — |
| 파일 고르기 | `rfd` | `rfd` | `rfd` (포털 필요) | 문서 고르기 · Photos | SAF · MediaStore |
| 암호 걸린 압축 파일 | 됨 | 안 됨 | 됨 | 안 됨 | 됨 |
| HDR 출력 | 됨 | 됨 | Wayland 에서 됨 | 끔 | 끔 |

## Android

- `platforms/android/rust` 가 cdylib `nabi-view-android` 로 빌드되고, `android_main` 이 `nabi_view::run_android` 를 부릅니다.
- `MainActivity` 는 `NativeActivity` 를 상속합니다. Java 와 Rust 는 `src/platform/android/mobile.c` 의 JNI 로 양쪽에서 부릅니다: Java → Rust 약 24개 메서드, Rust → Java 는 사진 고르기 · 공유 · 방향 · 썸네일 · 디코드 등.
- 권한은 사진 읽기 셋뿐입니다: `READ_EXTERNAL_STORAGE`(SDK 32 까지), `READ_MEDIA_IMAGES`, `READ_MEDIA_VISUAL_USER_SELECTED`. **INTERNET 권한이 없습니다.**
- minSdk 31, target 36, Vulkan 필수, 폴더블 접힘은 `androidx.window` 로 받습니다.

## iOS

- 별도 라이브러리가 아니라 `nabi-view` 실행 파일이 그대로 앱입니다(`src/main.rs` → `run_ios`).
- Xcode 프로젝트는 `build/ios.sh --xcode` 셸 단계 하나만 돌립니다: cargo 로 빌드하고, 실행 파일 · 언어별 `InfoPlist.strings` · 고지문 · `PrivacyInfo.xcprivacy` 를 .app 에 넣습니다.
- `src/platform/ios/mobile.m` 이 씬 델리게이트, 문서 고르기(보안 범위 북마크), Photos 권한과 삭제를 맡습니다.
- 사진은 iCloud 에서 내려받지 않습니다(`networkAccessAllowed = NO`).
- 개인정보 선언: 추적 없음, 수집 데이터 없음.

## macOS

- `mac_open.rs` 가 Finder 의 "이 앱으로 열기"(Apple 이벤트)를 받고, 새 창은 앱 인스턴스를 하나 더 띄웁니다.
- `mac_access.rs` 가 샌드박스 여부를 보고, 샌드박스면 읽기 전용 보안 범위 북마크를 `macos-bookmarks.plist` 에 보관합니다. 스토어 빌드의 권한은 샌드박스, 사용자가 고른 파일 읽기 · 쓰기, 앱 범위 북마크입니다.

## 미리보기 확장 (탐색기 · Finder 썸네일)

OS 가 모르는 형식(AVIF, JXL, QOI, EXR 등)의 썸네일과 미리보기를 앱의 디코더로 그려 주는 별도 부품입니다.

```mermaid
flowchart LR
  QL["macOS<br/>Quick Look 확장 2개 (Preview.m)"] --> ABI["nabi_preview.h<br/>C ABI: decode_path · decode_bytes · free"]
  WS["Windows<br/>COM 서버 (preview.cpp)"] --> ABI
  LT["Linux<br/>nabi-thumbnailer"] --> ABI
  ABI --> PR["platforms/preview/rust<br/>nabi-preview"]
  PR --> SP["src/preview.rs"]
  SP --> DEC["core::media::decode_still"]
```

- `src/preview.rs` 는 크레이트에서 밖으로 공개된 단 하나의 모듈입니다. 한도: 입력 64MiB, 한 변 2048px, 10초, 한 번에 하나.
- macOS 확장은 OS 가 이미 아는 형식은 건드리지 않습니다(AVIF, JXL, QOI, EXR, HDR, DDS, farbfeld 만).

## 네트워크와 개인정보

| 확인한 것 | 결과 |
|---|---|
| `src/` 의 HTTP 클라이언트 (reqwest, ureq, hyper, TcpStream) | 없음 |
| 원격 측정 · 분석 · 업데이트 확인 | 없음 |
| Android INTERNET 권한 | 없음 |
| Flatpak 네트워크 · 파일시스템 권한 | 없음 (wayland, x11, ipc, dri 만) |
| 바깥으로 나가는 것 | 설정 → 정보의 링크(홈페이지, 개인정보 처리방침, 의존성 주소)를 시스템 브라우저로 여는 것뿐 |

Linux 의 D-Bus 호출(화면 꺼짐 방지, 파일 위치 보기)은 같은 컴퓨터 안의 통신입니다.
