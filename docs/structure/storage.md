# 저장되는 것

> 분석 기준: v1.3.3 (커밋 31456fd). 코드를 읽기만 했습니다. 모두 `src/storage/mod.rs` 의 `Store` 를 거칩니다.

```mermaid
flowchart LR
  V["Viewer"] --> S["storage::Store"]
  S --> J["settings.json<br/>설정"]
  S --> Q["state.sqlite<br/>최근 · 북마크 · 창 크기"]
  V --> C["캐시 폴더<br/>display/ · thumbnails/"]
```

## 어디에 두는가

| | 설정 | 상태 DB | 캐시 |
|---|---|---|---|
| 데스크톱 | OS 설정 폴더의 `NabiView` (Linux 는 `nabi-view`) | OS 로컬 데이터 · 상태 폴더의 같은 이름 | OS 캐시 폴더의 `<앱>/v1` |
| 모바일 | 앱 데이터의 `config` | 앱 데이터의 `state` | OS 가 준 앱 캐시 |

(`src/storage/mod.rs:41-77`)

## settings.json

- 모델은 `src/core/settings.rs` 의 `Settings` 입니다: 보기, 정렬, 캐시 한도, 마우스 · 터치 동작, 단축키, 언어.
- 모르는 필드는 거부하고(`deny_unknown_fields`), 값마다 범위를 맞춥니다.
- 창이 여럿(프로세스가 여럿)이라, 저장할 때 `.lock` 파일을 잡고 처음 읽은 값 · 지금 파일 · 내 값을 **세 방향으로 합칩니다**. 다른 창이 바꾼 설정을 덮어쓰지 않으려는 것입니다(`:378-428`).

## state.sqlite 의 표

| 표 | 열 | 무엇 |
|---|---|---|
| `library` | id, kind, path, image, name, thumbnail | 최근(kind 0)과 북마크(kind 1). 경로는 OS 바이트 그대로 저장 |
| `workflow_folder` | id=1, destination | AI 워크플로를 저장할 폴더 |
| `recent_moves` | id, path | 이동 창의 최근 목적지 |
| `window_state` | id=1, width, height | 마지막 창 크기 |
| `app_migrations` | name | iOS 이전 작업 기록 (iOS 이전 때만 생김) |

(`:249`, `:356`, `:473-490`)

- 스키마 버전 번호는 없고, 이전 작업은 그때그때 코드로 합니다: 옛 `recent_folders` → `library`, Windows `\\?\` 경로 정리, iOS 소스 키 변경(먼저 `VACUUM INTO` 로 백업).

## 그 밖에 디스크에 생기는 것

| 무엇 | 어디 | 언제 지워지나 |
|---|---|---|
| 디스크 캐시 `display/*.nvic` | 캐시 폴더 | 한도를 넘으면 오래 안 쓴 것부터, 설정의 캐시 지우기 |
| 썸네일 `thumbnails/*.png` | 캐시 폴더 | 위와 같이 |
| 압축 해제 `nabi-archive-*` | 임시 폴더 | 닫을 때, 남은 것은 7일 뒤 |
| macOS 북마크 `macos-bookmarks.plist` | 상태 폴더 | 샌드박스에서 폴더 접근 권한을 다시 얻는 데 씀 |
| 모바일 가져온 파일 `selection-*` | 앱 안의 폴더 | 고른 파일을 앱 안으로 복사한 것 |
