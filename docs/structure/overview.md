# NABI View 한눈에

> 분석 기준: saro-lab/nabi-view 의 master, v1.3.3 (커밋 31456fd, 2026-12-04). 코드를 읽기만 했고 빌드와 실행은 하지 않았습니다.

## 무엇을 하는 프로젝트인가

Windows · macOS · Linux · iOS · Android 다섯 곳에서 도는 **로컬 이미지 뷰어**입니다. 폴더나 압축 파일(zip, 7z) 안의 이미지를 넘겨 보고(한 쪽 · 두 쪽 펼침, 만화 읽기 방향), 체크한 파일을 휴지통 · 이동 · 이름 정리 · 형식 변환하며, 이미지에 든 메타데이터(EXIF, ComfyUI 워크플로)를 봅니다.

| 항목 | 내용 |
|---|---|
| 언어 | Rust (edition 2024, toolchain 1.99.1), OS 연동부만 Objective-C · C · Java · C++ |
| 화면 | eframe/egui 0.37 + wgpu (즉시 모드 GUI, GPU 로 그림) |
| 크기 | 앱 코드 약 6만 3천 줄 (그중 시험 약 2만 1천 줄), vendor 약 11만 줄 |
| 화면 언어 | 32개 (`locales/*.json`), 아랍어 · 히브리어 등 RTL 포함 |
| 네트워크 | 앱 코드에 HTTP 클라이언트 없음. Android 는 INTERNET 권한 없음, 원격 측정 · 업데이트 확인 코드 없음 |
| 라이선스 | MIT |
| 이력 | 2026-11-08 v1.0.0 부터 2026-12-04 v1.3.3 까지 커밋 11개 (버전마다 한 커밋) |

## 폴더와 모듈

```mermaid
flowchart TD
  main["src/main.rs<br/>OS별 main"] --> app["src/app<br/>창 옵션 · 실행"]
  app --> viewer["src/ui/viewer<br/>Viewer: 화면 전부"]
  viewer --> core["src/core<br/>디코드 · 압축 파일 · 메타데이터 · 설정 모델"]
  viewer --> storage["src/storage<br/>settings.json · state.sqlite"]
  viewer --> i18n["src/i18n<br/>32개 언어"]
  viewer --> platform["src/platform<br/>OS 연동"]
  core --> platform
  platform --> native["src/platform/macos · ios · android<br/>Objective-C · C 브리지"]
  native --> hosts["platforms/<br/>Android Gradle · iOS Xcode · 스토어 설정"]
  shells["platforms/preview<br/>Quick Look · 탐색기 미리보기 · 썸네일러"] --> preview["src/preview.rs"]
  preview --> core
```

| 폴더 | 줄 수 | 하는 일 |
|---|---|---|
| `src/app` | 254 | 실행 인자 읽기, 창 옵션, `run_desktop` · `run_ios` · `run_android` |
| `src/ui` | 36,090 (시험 15,551) | `Viewer` 하나에 화면 전부. `viewer/` 아래 약 45개 파일이 `impl Viewer` 를 나눠 가짐 |
| `src/core` | 15,615 (시험 2,383) | 이미지 디코드 스레드, 압축 파일, 메타데이터, 캐시, 설정 · 명령 표, 파일 이동 · 이름 바꾸기 |
| `src/platform` | 6,887 | 파일 연결, 휴지통, 화면 꺼짐 방지, 폰트, OS 디코더, 모바일 브리지 |
| `src/storage` | 3,701 (시험 2,487) | 설정 파일과 SQLite 상태 DB |
| `src/i18n` | 575 | 번역 조회, 언어 고르기 (`catalogs.rs` · `language.rs` 는 생성 파일) |
| `platforms/` | 파일 89개 | Android 앱(Java + Gradle), iOS Xcode 프로젝트, macOS · Windows · Linux 패키지 설정, 미리보기 확장 |
| `build/` | 파일 36개 | Cargo 빌드 스크립트와 패키징 스크립트(sh · py · ps1) |
| `vendor/` | 약 11만 줄 | 고쳐 쓴 winit · epaint · egui-wgpu · zip, DMG 배치 도구 |
| `locales/` | 33개 | 언어별 JSON(키 407개)과 `manifest.json` |
| `licenses/` | — | 의존성의 라이선스 원문과 요약 |

## 시작 흐름 (데스크톱)

```mermaid
sequenceDiagram
  participant M as main.rs
  participant A as app::run_desktop
  participant S as storage::Store
  participant E as eframe
  participant V as ui::viewer::Viewer
  M->>A: run_desktop()
  A->>A: 폰트 준비, 실행 인자와 파일 경로 읽기
  A->>S: Store::new() · 저장된 창 크기 읽기
  A->>E: run_native (렌더러 Wgpu, 테두리 없는 창)
  E->>V: Viewer::new(cc, 첫 경로, store)
  V->>V: 경로가 없으면 라이브러리(최근 · 북마크)를 엶
  A->>V: 둘째 경로부터는 new_window (같은 실행 파일을 한 번 더 띄움)
  E->>V: 프레임마다 raw_input_hook → logic → ui
```

- 시작점은 `src/main.rs` 이고, OS 에 따라 `run_desktop` · `run_ios` 중 하나를 부릅니다. Android 는 `platforms/android/rust` 의 `android_main` 이 `run_android` 를 부릅니다(`src/app/mod.rs:101`, `:219`, `:226`).
- 창 하나가 프로세스 하나입니다. 새 창은 같은 실행 파일을 `--new-window` 로 다시 띄웁니다(`src/app/mod.rs:79`).
- 데스크톱에서 `--mobile-preview` 를 주면 390×844 창으로 모바일 화면을 그대로 볼 수 있습니다.

## 한 프레임에 하는 일

`Viewer` 의 `ui` (`src/ui/viewer/mod.rs:970`) 가 프레임마다 아래 차례로 돕니다.

```mermaid
flowchart LR
  a["언어 · 폰트 · HDR 맞춤"] --> b["OS 이벤트<br/>파일 열기 · 드롭 · 뒤로"]
  b --> c["백그라운드 결과 받기<br/>collect · poll_archive"]
  c --> d["입력<br/>키보드 · 마우스 · 터치"]
  d --> e["그리기<br/>canvas → 위 · 아래 바 → 창들 → 토스트"]
  e --> f["새 요청 넣기<br/>queue_images · queue_prefetch"]
```

- 입력은 모두 **명령 id** 로 바뀝니다. `src/core/commands.rs` 의 `COMMANDS` 표(명령 id, 번역 키, 기본 단축키)에서 찾아 `src/ui/viewer/actions.rs` 의 `run` 이 실행합니다. 마우스 버튼 · 휠 · 터치 제스처도 설정에서 명령 id 에 묶입니다.
- 무거운 일(디코드, 압축 풀기, 파일 작업, 메타데이터 읽기)은 모두 별도 스레드에서 하고, 끝나면 `request_repaint` 로 화면을 깨웁니다. async 는 쓰지 않습니다.

## 화면

| 화면 | 파일 | 하는 일 |
|---|---|---|
| 이미지 캔버스 | `viewer/canvas.rs` | 맞춤 · 확대 · 이동, 한 쪽 · 두 쪽, 회전 · 뒤집기, 확대 시 원본 해상도 조각 |
| 라이브러리 | `viewer/library.rs` | 최근 · 북마크 목록과 썸네일. 파일 없이 켜면 처음 보이는 화면 |
| 설정 | `viewer/settings.rs` | 일반, 파일 연결, 캐시, 마우스, 터치, 단축키 편집, 초기화, 정보 |
| 메타데이터 | `viewer/metadata.rs` | EXIF · ICC · PNG 텍스트를 검색되는 트리로. Tab 또는 I |
| 압축 파일 | `viewer/archive.rs` | zip · 7z 를 임시 폴더에 풀어 넘겨 봄, 암호 입력 |
| 체크한 파일 | `viewer/checked_files.rs` | Space 로 체크, 휴지통 · 이동 · 이름 정리, 되돌리기 |
| 변환 | `viewer/convert_images.rs` | JPEG · PNG · WebP · BMP · GIF · AVIF 로 일괄 변환 |
| AI 워크플로 | `viewer/ai_workflow.rs` | 이미지에 든 ComfyUI 워크플로 JSON 을 폴더에 저장 |
| 모바일 | `viewer/mobile_*.rs`, `ios_access.rs`, `android_sources.rs` | 홈, 가져오기, 스와이프, 사진 권한 |

## 더 볼 글

- [이미지 한 장이 화면에 나오기까지](image-flow.md)
- [저장되는 것](storage.md)
- [플랫폼별 구성](platforms.md)
- [쓰는 법](usage.md)
- [의존성](dependencies.md)
- [빌드와 배포](build.md)
