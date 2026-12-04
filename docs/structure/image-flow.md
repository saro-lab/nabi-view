# 이미지 한 장이 화면에 나오기까지

> 분석 기준: v1.3.3 (커밋 31456fd). 코드를 읽기만 했습니다.

## 요청에서 그리기까지

```mermaid
sequenceDiagram
  participant V as Viewer (UI 스레드)
  participant M as core::media::Media
  participant W as 디코드 스레드
  participant D as 디스크 캐시
  participant G as GPU 텍스처
  V->>M: queue_images: 보이는 쪽 요청 (칸 0 · 1)
  M->>W: Condvar 로 깨움
  W->>D: 캐시 조회 (경로 · 크기 · 수정 시각 · 요청 크기의 해시)
  alt 캐시에 있음
    D-->>W: QOI 로 저장된 화면 크기 이미지
  else 없음
    W->>W: decode: 형식별 디코더 → 축소 → sRGB 변환 → EXIF 방향
    W-->>D: nabi-cache 스레드가 나중에 저장
  end
  W-->>V: MediaEvent + request_repaint
  V->>G: collect: load_texture (HDR 이면 FP16 텍스처도)
  V->>G: canvas 가 그림
  V->>M: queue_prefetch: 이웃 쪽 미리 요청 (칸 4)
```

- UI 는 `Media::request_*` (`src/core/media/mod.rs:185`)로 요청하고, 다음 프레임의 `collect` (`src/ui/viewer/image_pipeline.rs:568`)에서 결과를 받습니다.
- 요청은 큐가 아니라 **정해진 칸**에 들어갑니다(보이는 쪽 둘, 폴더, 썸네일, 미리 읽기, 폴더 감시). 칸에 새 요청이 들어오면 앞선 일은 취소됩니다. 빠르게 넘길 때 밀린 디코드가 쌓이지 않게 하려는 설계입니다.
- 요청 크기는 1024 · 2048 · 4096 가운데 하나로 올림됩니다. 확대하거나 실제 크기로 볼 때는 4096 까지 요청합니다.

## 스레드

| 스레드 | 하는 일 | 자리 |
|---|---|---|
| `nabi-visible` | 지금 보이는 쪽 디코드 | `src/core/media/mod.rs:379` |
| `nabi-background` | 이웃 쪽 미리 읽기. 보이는 쪽 요청이 오면 양보하고 다시 줄 섬 | `:380` |
| `nabi-thumbnail` | 썸네일 | `:381` |
| 폴더 감시 | 350ms 마다 폴더 변화 확인 | `:38` |
| `nabi-cache` | 디코드한 이미지를 디스크 캐시에 씀 | `src/core/media/persistent.rs:74` |
| 영역 작업자 | 확대한 부분만 원본 해상도로 디코드 | `src/core/media/regions.rs` |
| animation | 움직이는 이미지마다 하나, 동시에 최대 2개 | `src/core/media/animation.rs` |
| `memory-monitor` | 1초마다 시스템 메모리를 재서 캐시 예산을 줄이고 늘림 | `src/core/cache.rs:31` |
| `archive-cleanup` | 7일 넘은 압축 해제 임시 폴더 삭제 | `src/core/archive.rs:98` |

스레드 사이는 `Mutex` + `Condvar` 와 `mpsc` 채널로만 잇습니다.

## 형식별 디코더

`decode` (`src/core/media/mod.rs:1012`)가 확장자로 먼저 가르고, 그 뒤 파일 내용을 보고 형식을 다시 맞춥니다. 지원 확장자는 32개입니다(`:26`).

| 형식 | 디코더 | 비고 |
|---|---|---|
| PNG | 직접 짠 줄 단위 축소기 (`regions.rs`) | 1기가픽셀까지. 인터레이스 · APNG 는 `image` 로 |
| JPEG | Windows · macOS · iOS 는 OS 디코더, 그 밖은 `jpeg-decoder` | 축소 디코드 |
| AVIF | `libavif-sys` (libavif + libaom, C) | 정지 · 시퀀스 |
| JPEG XL | `jxl-oxide` | 영역만 디코드 가능 |
| HEIC · HEIF · RAW (dng, cr2, cr3, nef, arw, raf) | OS 코덱: Windows WIC, macOS · iOS ImageIO, Android ImageDecoder | Linux 는 "플랫폼 코덱이 필요" 오류 |
| SVG | `resvg` | 바깥 이미지 참조는 끔, 시스템 폰트 사용 |
| GIF · WebP · BMP · TIFF · ICO · TGA · QOI · PNM · EXR · HDR · DDS · farbfeld | `image` | GIF · WebP · APNG · AVIF 는 움직임 재생 |

안전 한도: 파일 256MiB, 6400만 화소, 한 변 32768px, 화면용 출력 600만 화소(`:31-35`). 디코드 시간 · 프레임 수 · 메타데이터 크기에도 한도가 있습니다.

## 색과 HDR

- ICC 프로파일은 `moxcms` 로 sRGB 로 바꿉니다(`src/core/media/color.rs:64`).
- PQ · HLG 신호가 있는 AVIF · PNG 와 float 이미지는 SDR 용 이미지와 f32 원본 두 가지를 만듭니다.
- 화면이 HDR 이면 `src/ui/hdr.rs` 가 FP16 텍스처로 올리고, 모니터 밝기 여유를 Windows(DisplayConfig) · Wayland(color management) · macOS(EDR)에서 읽어 맞춥니다. 이 부분이 egui-wgpu 를 고쳐 쓰는 이유입니다([의존성](dependencies.md)).

## 캐시 세 겹

| 캐시 | 어디 | 무엇 | 한도 |
|---|---|---|---|
| 메모리 | `Viewer.pictures` (`src/ui/viewer/image_pipeline.rs`) | 올려 둔 텍스처 | 설정값: 기본 1000장, 2048MB. 메모리가 모자라면 `cache.rs` 의 `Policy` 가 예산을 0 으로 내림 |
| 디스크 | 캐시 폴더의 `display/<해시>.nvic` | 화면 크기 이미지(QOI) | 기본 데스크톱 2048MB, 모바일 1024MB. 오래 안 쓴 것부터 지움 |
| 썸네일 | 캐시 폴더의 `thumbnails/` | 256px PNG | 디스크 캐시와 같이 정리 |

- 디스크 캐시 키는 경로 · 크기 · 수정 시각 · 요청 크기 · 버전의 해시라서, 파일이 바뀌면 저절로 새로 만듭니다(`src/core/disk_cache.rs:101`).
- 움직이는 이미지와 HDR 프레임은 디스크에 저장하지 않습니다.

## 미리 읽기

- `src/ui/viewer/prewarm.rs` 가 차례를 정합니다: 다음 쪽 → 바로 앞 쪽 → 그 뒤.
- 데스크톱은 폴더를 한 바퀴 돌아가며 장수 한도까지, 모바일은 앞 5장 · 뒤 2장만 메모리에 두고 10장까지는 디스크 캐시만 데웁니다.
- 데스크톱은 쉬는 동안 라이브러리의 폴더들도 디스크 캐시에 미리 채웁니다(`src/ui/viewer/prefill.rs`).

## 압축 파일

```mermaid
flowchart LR
  a["zip · 7z 열기"] --> b["작업 스레드에서<br/>임시 폴더 nabi-archive-* 에 풀기"]
  b --> c["풀린 파일 ↔ (압축 파일, 안쪽 경로) 표"]
  c --> d["보통 폴더처럼 넘겨 봄"]
  b -. 암호 필요 .-> e["암호 창"]
```

- 한도: 1만 쪽, 쪽당 256MiB, 모두 8GiB(`src/core/archive.rs:11-13`).
- 암호 걸린 zip · 7z 는 Windows · Linux · Android 에서만 열립니다. macOS · iOS 빌드는 암호화 기능을 뺀 zip(`vendor/zip-apple`)을 쓰고 "암호화는 지원 안 함"으로 답합니다. 이유는 문서에 없고, 두 `Info.plist` 가 `ITSAppUsesNonExemptEncryption=false` 로 적혀 있어 App Store 수출 규정 때문으로 보입니다(추정).
- 압축 파일 안에서는 이동 · 이름 바꾸기 같은 파일 명령을 막습니다.

## 메타데이터와 AI 워크플로

- `src/core/metadata/` 가 EXIF · ICC · IPTC · PNG 텍스트 청크를 읽어 트리로 만듭니다. 값이 JSON 이면 펼쳐 보여 줍니다.
- 구조까지 읽는 것은 **ComfyUI 워크플로** 하나입니다: PNG 의 `workflow` 텍스트나 EXIF 에서 찾아 노드 수와 모델 이름(`CheckpointLoaderSimple` · `UNETLoader`)을 뽑습니다(`src/core/metadata/workflow.rs`).
- Stable Diffusion WebUI 의 `parameters` 글은 그대로 맨 위에 보여 주기만 합니다.
