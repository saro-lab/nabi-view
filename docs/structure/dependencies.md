# 의존성

> 분석 기준: v1.3.3 (커밋 31456fd) 의 `Cargo.toml`. `THIRD_PARTY.md` 는 전이 의존성까지 Rust 패키지 482개라고 적고 있습니다.

```mermaid
flowchart TD
  app["nabi-view"] --> gui["화면<br/>eframe · egui · wgpu · winit"]
  app --> img["이미지<br/>image · jxl-oxide · libavif-sys · resvg · jpeg-decoder · png"]
  app --> color["색<br/>moxcms · half"]
  app --> arc["압축 파일<br/>zip · sevenz-rust2 · flate2"]
  app --> data["저장<br/>rusqlite · serde · serde_json"]
  app --> os["OS 연동<br/>windows · zbus · wayland · rfd · trash · android-activity"]
  gui --> vend["vendor/ 에서 고쳐 씀<br/>winit · epaint · egui-wgpu"]
  arc --> vz["vendor/zip-apple<br/>macOS · iOS 전용"]
```

## 직접 쓰는 라이브러리

| 라이브러리 | 버전 | 왜 쓰는가 |
|---|---|---|
| `eframe` (egui) | 0.37.0 | 화면 전체. 즉시 모드 GUI, wgpu 렌더러, Wayland · X11 |
| `image` | 0.25.10 | JPEG, PNG, WebP, GIF, BMP, TIFF, ICO, TGA, QOI, PNM, EXR, HDR, DDS, farbfeld 디코드와 변환 |
| `jxl-oxide` | 0.12.6 | JPEG XL |
| `libavif-sys` | 0.17.0 | AVIF 읽기 · 쓰기 (libavif + libaom, C 라이브러리를 같이 빌드) |
| `resvg` | 0.49.0 | SVG 그리기 |
| `jpeg-decoder` | 0.3 | JPEG 축소 디코드 (OS 디코더가 없는 곳) |
| `png` | 0.18.1 | PNG 줄 단위 읽기, 청크 다루기 |
| `moxcms` | 0.9.2 | ICC 프로파일 → sRGB 색 변환 |
| `half` | 2.7.1 | HDR 용 16비트 float |
| `kamadak-exif` | 0.6.2 | EXIF 읽기 |
| `fontdb` · `ttf-parser` · `ab_glyph` | 0.24 · 0.25 · 0.2 | 시스템 폰트를 찾아 언어별로 고름 |
| `rusqlite` (bundled) | 0.42.0 | 상태 DB. SQLite 를 같이 빌드 |
| `serde` · `serde_json` | 1.0 | 설정 파일, 번역, 메타데이터 JSON |
| `zip` | 9.5.1 | zip 읽기 (AES 포함). macOS · iOS 는 `vendor/zip-apple` |
| `sevenz-rust2` | 0.25.0 | 7z 읽기. AES 는 macOS · iOS 밖에서만 |
| `flate2` | 1.1 | PNG zTXt 등 압축 풀기 |
| `dirs` | 7.0.0 | OS 의 설정 · 캐시 폴더 위치 |
| `tempfile` | 3.27.0 | 임시 폴더, 원자적 쓰기 |
| `rfd` | 0.18.0 | 파일 · 폴더 고르기 창 (데스크톱) |

## OS 별

| OS | 라이브러리 | 왜 |
|---|---|---|
| Windows | `windows` 0.62.2, `wgpu` (dx12), `winit` | WIC 디코더, 셸, 레지스트리, 모니터 밝기 |
| Linux | `zbus`, `wayland-client`, `wayland-protocols`, `trash`, `libc` | D-Bus, HDR 색 관리, 휴지통 |
| Android | `android-activity` (native-activity) | NativeActivity 에 붙기 |
| macOS · iOS | (크레이트 없음) | `build/cargo.rs` 가 Objective-C 를 `cc` 로 컴파일해 AppKit · UIKit · ImageIO · Photos 를 직접 링크 |

## 고쳐서 쓰는 것 (`vendor/`)

`Cargo.toml` 의 `[patch.crates-io]` 로 crates.io 판을 바꿔 끼웁니다.

| 폴더 | 원본 | 무엇을 고쳤나 | 적어 둔 곳 |
|---|---|---|---|
| `vendor/winit` | winit 0.30.13 | Android: 종료 후 다시 만들기. iOS: UIWindowScene 연결과 화면 크기. macOS: 비공개 WindowServer 호출 제거(App Review 2.5.1) | `vendor/winit/NABI-PATCH.md` |
| `vendor/egui-wgpu` | egui-wgpu 0.37.0 | HDR: 화면 색 공간 지정, FP16 텍스처, 출력 밝기 배율, `prefer_hdr` 스위치 | `vendor/egui-wgpu/NABI-PATCH.md` |
| `vendor/epaint` | epaint 0.37.0 | 양방향 글(RTL) 배치와 커서 위치 | `vendor/epaint/PATCH.md` |
| `vendor/zip-apple` | zip 9.5.1 | 옛 ZipCrypto 를 기능 스위치로 떼어 냄. macOS · iOS 는 암호화 기능 둘 다 끄고 씀 | `vendor/zip-apple/UPSTREAM.md` |
| `vendor/dmg-layout` | ds_store 1.3.1, mac_alias 2.2.2 | DMG 창 배치를 만드는 빌드 도구(Python). 앱에는 안 들어감 | `THIRD_PARTY.md` |

upstream 을 올릴 때는 이 다섯 곳의 패치를 다시 얹어야 합니다. egui 0.37 과 winit 0.30.13 에 묶여 있는 셈입니다.

## 라이선스 관리

- 앱 코드는 MIT.
- `build/notices.py` 가 `cargo metadata` 로 `THIRD_PARTY_NOTICES.txt` 를 만들어 앱에 넣습니다(설정 → 정보 → 오픈 소스 라이선스).
- `licenses/direct-dependencies.json` 은 직접 의존성 요약이고 정보 화면에 박혀 들어갑니다. `licenses/upstream/` 은 원문 보관입니다.
- MPL-2.0 인 `option-ext` 는 고치지 않고 쓰며 소스 주소를 `THIRD_PARTY.md` 에 적어 두었습니다.
