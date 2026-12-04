# 쓰는 법

> 분석 기준: v1.3.3 (커밋 31456fd). README 와 코드에서 읽은 것이고, 이 맥에서 빌드하거나 실행해 보지는 않았습니다.

## 실행 인자

`src/app/mod.rs:101` 의 `run_desktop` 이 읽습니다.

| 인자 | 뜻 |
|---|---|
| `<경로>` | 그 이미지 · 폴더 · 압축 파일을 엶. 둘째 경로부터는 창을 하나씩 더 띄움 |
| `--new-window` | 새 창으로 띄울 때 앱이 스스로 붙이는 표시 |
| `--mobile-preview` | 데스크톱에서 모바일 화면(390×844)으로 실행. 설정과 상태는 캐시 폴더의 `NabiView/mobile-preview` 에 따로 둠 |
| (없음) | 라이브러리(최근 · 북마크)를 엶 |

## 개발 명령

| 하려는 것 | 명령 |
|---|---|
| 실행 | `cargo run --locked --release` |
| 시험 | `cargo test --locked --release` |
| 모바일 화면을 데스크톱에서 | `sh mobile.sh preview` |
| 패키지까지 빌드 | `sh build.sh native --full` (Windows 는 `.\build.bat native --full`) |
| 인자 없이 `sh build.sh` | 한국어 메뉴가 뜸 |
| 번역 생성 파일 검사 | `python3 build/locales.py --check` |

빌드에 필요한 도구와 OS 별 명령은 [빌드와 배포](build.md)에 있습니다.

## 기본 단축키

`src/core/commands.rs` 의 `COMMANDS` 표에서 뽑았습니다. `Primary` 는 macOS 에서 Cmd, 그 밖에서 Ctrl 입니다. 설정의 단축키 편집에서 모두 바꿀 수 있습니다.

| 묶음 | 명령 | 키 |
|---|---|---|
| 넘기기 | 이전 · 다음 (펼침 단위) | ← → (또는 A · D) |
| | 한 쪽씩 | Alt+← · Alt+→ |
| | 처음 · 끝 | Home · End (또는 W · S) |
| 보기 | 전체 맞춤 · 실제 크기 | 0 · 1 |
| | 확대 · 축소 | = · - |
| | 한 쪽 보기 | P |
| | 펼침을 한 쪽 밀기 | [ · ] |
| | 회전 · 좌우 뒤집기 · 상하 뒤집기 | R · T · Y |
| | 전체 화면 | Primary+Enter (또는 F) |
| | 컨트롤 숨기기 | H |
| | 슬라이드쇼, 간격 줄이기 · 늘리기 | Q, `,` · `.` |
| 파일 | 열기 · 폴더 열기 | Primary+O · Primary+Shift+O |
| | 체크 | Space |
| | 체크하고 이전 · 다음 | Shift+← · Shift+→ |
| | 모두 선택 | Primary+A |
| | 이동 | M |
| | 휴지통 · 되돌리기 | Delete (또는 Backspace) · Primary+Z |
| | 북마크 추가 | B |
| | 파일 위치 보기 | L |
| 정보 | 메타데이터 | Tab (또는 I) |
| | 설정 · 정보 | Primary+, · F1 |
| 창 | 창 닫기 · 모두 닫기 | Primary+W (또는 Esc) · Primary+Q |

기본 키가 없는 명령(메뉴나 직접 지정한 키로 실행): 새 창, 이미지 변환, 이름 정리, AI 워크플로, 두 쪽 보기 전환, 왼쪽 회전, 무작위 차례, 너비 · 높이 맞춤, 읽기 방향 뒤집기, 첫 쪽 혼자 보기, 설정 내보내기 · 가져오기, 공유 · 화면 방향(모바일).

## UI 를 고치는 곳

egui 는 즉시 모드 GUI 라 HTML · CSS 가 없고, 화면은 모두 Rust 코드입니다. 고치면 다시 컴파일해야 보입니다(핫 리로드 없음).

```mermaid
flowchart LR
  a["무엇을 바꿀지<br/>말이나 스크린샷"] --> b["Rust 코드 고침"]
  b --> c["cargo run 으로 다시 빌드"]
  c --> d["창에서 확인"]
  d --> e["cargo test 로<br/>UI 시험 확인"]
```

| 바꾸고 싶은 것 | 파일 |
|---|---|
| 색 (바 · 표면 · 강조색 · 체크 색 등 11개) | `src/ui/viewer/mod.rs:60-99` |
| 바 높이 · 썸네일 크기 · 터치 크기 · 확대 단계 | `src/ui/viewer/mod.rs:100-115` |
| egui 기본 스타일 (어두운 테마) | `src/ui/viewer/mod.rs:481` 근처 |
| 위 · 아래 바, 썸네일 줄 | `src/ui/viewer/chrome.rs`, 크기 계산은 `chrome_layout.rs` |
| 아이콘 (그림 파일이 아니라 코드로 그린 선) | `src/ui/viewer/chrome_icons.rs` |
| 메뉴 묶음 | `src/ui/viewer/menu.rs` |
| 창 · 대화상자 틀, 입력 칸 | `src/ui/viewer/overlay.rs`, `forms.rs` |
| 설정 · 라이브러리 · 메타데이터 화면 | `settings.rs`, `library.rs`, `metadata.rs` |
| 모바일 바 · 스와이프 · 홈 | `mobile_chrome.rs`, `mobile_swipe.rs`, `mobile_home.rs` |
| 글자 (문구) | `locales/<언어>.json` |
| 단축키 · 마우스 기본값 | `src/core/commands.rs`, `src/core/settings.rs` |

- `src/ui/tests/` 에 배치를 재는 시험이 많아서, 크기를 바꾸면 시험도 같이 맞춰야 할 수 있습니다.
- 남의 저장소를 받아 온 것이라 여기서 고친 것은 이 폴더에만 남습니다. upstream 새 판을 받을 때 고친 자리가 겹치면 충돌을 풀어야 합니다.

## 번역 고치기

1. `locales/<언어>.json` 을 고칩니다(언어 목록은 `locales/manifest.json`).
2. `python3 build/locales.py` 를 돌리면 `src/i18n/catalogs.rs` · `language.rs`, 두 `Info.plist`, Android `app_name.xml`, Linux `.desktop` 이 다시 만들어집니다.
3. CI 는 `--check` 로 생성 파일이 맞는지 봅니다.
