# EasyRPG Rust

EasyRPG Player(RPG Maker 2000/2003 호환 플레이어)의 Android용 엔진을 Rust로 옮기는 프로젝트입니다.
Java 화면과 SDL3는 원본을 그대로 쓰고, 네이티브 라이브러리만 Rust로 바꿉니다.

게임 데이터를 다루는 부분, 맵·이벤트·파티·메시지의 규칙, 메뉴·상점·저장과 그 화면, 전투, 음악과 효과음, Maniac과 DynRPG 같은 패치는 Rust로 옮겼습니다(`rust/`).
시험 앱은 휴대폰 폴더에 넣은 게임을 목록에서 골라 실행합니다.
그 밖에 원본과 비교하기 위한 기준 프로그램이 있습니다.

| 폴더 | 내용 |
|---|---|
| `android/` | 원본 앱의 Java 코드와 Gradle 빌드 |
| `android/native/` | `libeasyrpg_android.so`, `libgamebrowser.so`를 만드는 Rust 코드 |
| `rust/` | Rust로 옮긴 엔진. 게임 파일 읽기, 맵·이벤트·메시지의 규칙, 메뉴·상점·저장, 전투, 패치, 화면 그리기, 소리까지 옮겼습니다. 부분별 상태는 [rust/README.md](rust/README.md), 코드 구조는 [rust/ARCHITECTURE.md](rust/ARCHITECTURE.md)에 있습니다(영어). 함께 빌드되는 `headless`는 원본과 비교할 때 쓰는 명령줄 프로그램입니다 |
| `reference/` | 원본 엔진을 화면 없이 돌리는 프로그램, 원본에 적용하는 패치, 비교용 시나리오와 검사 스크립트, 속도 비교 스크립트, 원본의 연산 속도와 비교 결과(`benchmarks.md`) |

## 시험 APK 빌드

필요한 것: JDK 17 이상, Android SDK(platform 37, build-tools 37, NDK 28.2.13676358), Rust 1.95 이상,
`rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android`,
`cargo install cargo-ndk --version 4.1.2 --locked`.

```sh
cd android
./gradlew :app:assembleDebug     # app/build/outputs/apk/debug/app-debug.apk
```

APK 하나에 네 종류의 기기용 엔진이 모두 들어갑니다. 한 종류만 필요하면 `-PABI_FILTERS=arm64-v8a`를 붙이세요.
빌드가 짧아지고 APK가 작아집니다. 요즘 휴대폰은 대부분 `arm64-v8a`이고, 오래된 휴대폰은 `armeabi-v7a`,
PC 에뮬레이터와 일부 크롬북은 `x86`이나 `x86_64`입니다. Android 6.0부터 설치할 수 있습니다.

같은 서명으로 계속 업데이트하려면 `TEST_STORE_FILE`, `TEST_STORE_PASSWORD`, `TEST_KEY_ALIAS`를 `-P`로 넘깁니다.

APK에 게임을 함께 넣을 수도 있습니다. 게임은 ZIP 파일로 묶고, ZIP 안에서는 맨 위나 폴더 하나 안에 두면 됩니다.
두 방법 중 하나를 고르세요. 넣은 파일은 저장소에 올라가지 않습니다.

- `android/app/src/main/assets/games/`에 넣은 파일은 앱이 게임 목록을 처음 열 때 휴대폰의 `games` 폴더로 한 번 복사합니다.
  그래서 목록에 자기 게임과 함께 나옵니다. 휴대폰에서 지운 게임은 다시 복사하지 않습니다.
  앱을 업데이트해도 이미 복사한 이름의 게임은 그대로 둡니다. 게임의 새 버전은 다른 파일 이름으로 넣어 주세요.
- `android/app/src/main/assets/game.zip`이 있으면 앱이 목록 없이 바로 그 게임만 시작합니다. 게임 하나를 앱으로 만들 때 쓰는 원본의 기능입니다.

## 휴대폰에 게임 넣기

1. 휴대폰의 내장 저장소에 빈 폴더를 하나 만듭니다. 예: `Documents/easyrpg`. Android 11부터는 저장소 맨 위와 다운로드 폴더를 앱에 줄 수 없습니다.
2. 앱을 처음 켜면 나오는 "EasyRPG 폴더 선택"을 누르고 그 폴더를 고릅니다. 앱이 그 안에 `games`, `rtp`, `saves` 같은 폴더를 만듭니다.
3. 파일 관리자 앱이나 USB로 연결한 컴퓨터로 게임을 `games`에 넣습니다. 게임 폴더를 통째로 넣어도 되고 ZIP이나 LZH 파일 그대로 넣어도 됩니다.
   RAR, 7z, EXE는 먼저 풀어야 합니다. 폴더 안에 또 폴더가 있으면 세 단계까지 찾습니다.
4. 목록에서 게임을 누르면 시작합니다. 앱을 켜 둔 채 게임을 넣었으면 "새로고침"을 누르세요.

- 짧은 한국어·일본어 제목은 깨져 보일 수 있습니다. 게임의 메뉴에서 "게임 언어 선택"으로 언어를 고르면 제목이 바로잡히고, 게임도 그 언어로 읽습니다.
- RTP(여러 게임이 함께 쓰는 그림과 소리)가 필요한 게임은 RPG Maker 2000용을 `rtp/2000`, 2003용을 `rtp/2003`에 넣어 주세요. 설정의 "EasyRPG 폴더"에서 찾았는지 볼 수 있습니다.
- MIDI 음악은 내장 음원으로 연주합니다. 더 좋은 소리를 원하면 사운드폰트(`.sf2`) 파일을 `soundfonts`에 넣고 앱 설정의 오디오에서 고르세요.
- 세이브 파일은 그 게임의 폴더 안에 생기고, ZIP이나 LZH로 넣은 게임은 `saves` 안의 같은 이름 폴더에 생깁니다. PC의 세이브 파일도 같은 곳에 두면 읽습니다.
- 다른 엔진(RPG Maker XP, VX, MV 등)의 게임은 이름만 나오고 실행되지 않습니다.
- 기록은 `saves/easyrpg-player.log`에 있습니다. `game.zip`을 넣은 앱에서는 휴대폰의 `Android/data/org.easyrpg.player.rust/files/easyrpg-player.log`입니다.

### 지금 되는 것과 안 되는 것

맵과 이벤트, 메시지, 메뉴, 저장과 불러오기, 설정, 상점, 여관, 이름 입력, 게임 오버 화면, 전투(2000과 2003 방식), 음악과 효과음(WAV, MP3, OGG, MIDI, 트래커 음악 MOD·XM·S3M·IT), 디버그 메뉴, 패치는 원본과 같게 움직입니다.
원본처럼 Maniac 패치, EasyRPG가 직접 지원하는 DynRPG 플러그인, KeyPatch, PowerMode 2003과 작은 패치들을 지원합니다. 다른 DynRPG 플러그인(`DynPlugins` 폴더의 DLL)은 Windows 프로그램이라 원본도 실행하지 못합니다.
게임 폴더의 글꼴(`Font/Font`, `Font/Font2`: TTF, OTF, TTC, WOFF, FON, FNT, BDF)과 게임에 든 GUS 음원(`wildmidi.cfg`)도 씁니다.
게임에 번역(`Language` 폴더)이 들어 있으면 게임을 시작할 때나 타이틀 화면에서 언어를 고를 수 있습니다.
디버그 메뉴는 게임의 메뉴에서 "디버그 모드에서 실행"으로 시작한 뒤, 버튼 배치에 "디버그 메뉴 열기" 버튼을 추가하면 열 수 있습니다.

EasyRPG 편집기의 XML 프로젝트는 열지 못합니다.

오류가 나면 빨간 화면에 내용이 나오고, 아무 버튼이나 누르거나 화면을 건드리면 게임 목록으로 돌아갑니다.
게임 중에 뒤로 가기를 누르면 나오는 "오류 보고하기"는 기록 파일과 세이브 파일을 붙인 메시지를 만듭니다. 받을 사람은 직접 고릅니다.
이 앱의 오류는 원본의 EasyRPG 팀에 보내지 말아 주세요.

## Rust 엔진 빌드와 검사

Rust 1.95 이상이 필요합니다.

```sh
cd rust
cargo build --release                        # rust/target/release/headless가 생김
cargo test                                   # 자체 테스트
cargo clippy --all-targets -- -D warnings    # 코드 검사
```

게임 목록과 휴대폰 폴더를 다루는 부분은 Java를 거칩니다. APK를 한 번 빌드한 뒤 PC에서 휴대폰 없이 검사할 수 있습니다.
Java 21과 PC용 `libSDL3.so`가 필요하고, `GAME`은 제목 그림이 있는 작은 게임의 폴더입니다.

```sh
android/native/test/run.sh GAME PATH/libSDL3.so    # 마지막 줄이 All right이면 통과
```

## 원본 엔진과 비교

아래 명령은 저장소 맨 위 폴더에서 실행합니다. `WORK_DIR`는 저장소 밖의 작업 폴더 경로로 바꿔 주세요.
내려받은 원본, 빌드 결과, 비교 결과가 모두 그 안에 들어갑니다. Python 3이 필요하고, 그 밖에 필요한
시스템 패키지는 `reference/build.sh` 맨 위에 적혀 있습니다.

```sh
reference/build.sh WORK_DIR      # 원본을 받아 패치하고 빌드, TestGame 데이터를 XML로 변환
reference/scenarios.py run --data WORK_DIR/xml --games WORK_DIR/testgame \
    --engine WORK_DIR/build/player/headless --out WORK_DIR/run-a
# 두 번째 실행: 위의 run 명령에서 --out만 WORK_DIR/run-b로 바꿔 한 번 더 실행
reference/scenarios.py compare WORK_DIR/run-a WORK_DIR/run-b
```

시나리오는 시험용 게임을 정해진 입력으로 자동 실행하는 것입니다. 프레임마다 난수, 위치, 스위치, 변수, 파티 등의
상태를 한 줄로 기록하고 두 실행을 비교합니다. `-- --layers state,pixels`를 덧붙이면 화면의 모든 픽셀도 비교합니다. 다르면 처음 달라진 프레임과 항목을 알려 줍니다.
Rust 엔진은 기본 시나리오의 전투, 맵에서만 진행하는 시나리오 세 묶음(시험용 게임 548개, 무작위로 만든 게임 599개, 그림이 들어간 무작위 게임 576개),
메뉴·상점·저장을 지나가는 시나리오 두 묶음, 무작위로 만든 전투 게임과 패치 게임으로 상태와 화면을 원본과 비교합니다.
실행 방법은 [rust/README.md](rust/README.md)에 있습니다.

### 원본과 Rust 결과 비교

Rust로 옮긴 부분은 검사 스크립트 여덟 개로 비교합니다. 같은 입력을 원본과 Rust의 `headless`에 주고 결과가 같은지 봅니다.
위의 `reference/build.sh`와 `cargo build --release`를 먼저 실행해 주세요.

```sh
set -- --cpp WORK_DIR/build/player/headless --rust rust/target/release/headless --data WORK_DIR/testgame
python3 reference/check_text.py "$@"   # 글자 인코딩, 파일 이름 비교 규칙, INI 파일, 글자 그리기
python3 reference/check_detect.py "$@" # 게임의 글자 인코딩 알아내기
python3 reference/check_files.py "$@"  # 폴더와 압축 파일에서 찾기
python3 reference/check_ops.py "$@"    # 변수, 스위치, 난수, 그리기, 그림 파일
python3 reference/check_lcf.py "$@"    # 게임 데이터 파일 읽기와 쓰기
python3 reference/check_exe.py "$@"    # RPG_RT.exe에서 버전과 패치 알아내기
python3 reference/check_rules.py "$@"  # 전투 규칙: 명중, 데미지, 상태, 적과 자동 전투의 행동
python3 reference/check_setup.py "$@"  # 게임을 시작할 때 정하는 것: 엔진, 패치, 폴더, 옵션, 오류
```

마지막 줄이 `0 different`로 끝나면 통과입니다. 그 위의 숫자는 참고용입니다. 일부러 망가뜨린 파일에서는
원본이 비정상 종료하거나 엉뚱한 결과를 내기도 하는데, 그런 경우는 개수만 세고 실패로 치지 않습니다.

- `check_lcf.py`에 `--saves WORK_DIR/run-a`를 더하면 시나리오가 만든 세이브 파일도 비교합니다.
- `check_files.py`가 `the driver uses an old Lhasa`라고 알리면, 원본이 쓰는 LZH 라이브러리(Lhasa)가 0.6보다 오래되어
  무작위로 만든 LZH 헤더는 비교하지 않았다는 뜻입니다.
- 다른 옵션은 `--help`로 볼 수 있습니다.

### 원본을 빌드하지 않고 비교

`rust/app-cases/`에는 원본이 낸 결과 509건이 기록되어 있어, 원본을 빌드하지 않고도 몇 초 안에 비교할 수 있습니다.
위의 스크립트보다 적은 경우만 확인하므로 큰 변경 뒤에는 스크립트도 실행해 주세요.
방법은 [rust/app-cases/README.md](rust/app-cases/README.md)에 있습니다.

### 연산 속도 비교

변수, 스위치, 그리기의 속도를 원본과 비교합니다. 지금까지의 결과는 [reference/benchmarks.md](reference/benchmarks.md)에 있습니다. `reference/build.sh` 외에 clang과 Google Benchmark 개발 패키지가 필요합니다.
다른 작업이 없을 때 실행해 주세요.

```sh
reference/build_bench.sh WORK_DIR                # 원본의 측정 프로그램 빌드
(cd rust && cargo bench --bench ops --no-run)    # Rust의 측정 프로그램 빌드, 만들어진 파일 이름(ops-…)이 나옴
python3 reference/bench_ops.py --cpp WORK_DIR/build/bench/headless --rust rust/target/release/deps/ops-…
```

마지막 명령의 `ops-…`는 두 번째 명령이 알려 준 이름으로 바꿔 주세요.

## 라이선스

GPLv3 이상. 원본은 [EasyRPG Player](https://github.com/EasyRPG/Player)이며 이 저장소의 코드는 그 파생물입니다.
다른 구성 요소는 [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES)를 보세요.
