# EasyRPG Rust

EasyRPG Player(RPG Maker 2000/2003 호환 플레이어)의 Android용 엔진을 Rust로 옮기는 프로젝트입니다.
Java 화면과 SDL3는 원본을 그대로 쓰고, 네이티브 라이브러리만 Rust로 바꿉니다.

**아직 게임을 실행할 수 없습니다.** 지금 있는 것은 원본과 비교하기 위한 기준 프로그램과,
Rust 라이브러리가 원본 앱 안에서 동작하는지 확인하는 시험 앱입니다.

| 폴더 | 내용 |
|---|---|
| `android/` | 원본 앱의 Java 코드와 Gradle 빌드 |
| `android/native/` | `libeasyrpg_android.so`, `libgamebrowser.so`를 만드는 Rust 코드 |
| `reference/` | 원본 엔진을 화면 없이 돌리는 프로그램, 원본에 적용하는 패치, 비교용 시나리오, 원본의 연산 속도 기준값(`benchmarks.md`) |

## 시험 APK 빌드

필요한 것: JDK 17 이상, Android SDK(platform 37, build-tools 37, NDK 28.2.13676358), Rust 1.85 이상,
`rustup target add aarch64-linux-android`, `cargo install cargo-ndk --version 4.1.2 --locked`.

```sh
cd android
./gradlew :app:assembleDebug     # app/build/outputs/apk/debug/app-debug.apk
```

`android/app/src/main/assets/game.zip`이 있으면 게임 목록 없이 바로 시작합니다. 시험 앱은 파일이 있는지만 확인합니다.
같은 서명으로 계속 업데이트하려면 `TEST_STORE_FILE`, `TEST_STORE_PASSWORD`, `TEST_KEY_ALIAS`를 `-P`로 넘깁니다.

## 원본 엔진과 비교

```sh
reference/build.sh WORK_DIR      # 원본을 받아 패치하고 빌드, TestGame 데이터를 XML로 변환
reference/scenarios.py run --data WORK_DIR/xml --games WORK_DIR/testgame \
    --engine WORK_DIR/build/player/headless --out WORK_DIR/run-a
reference/scenarios.py compare WORK_DIR/run-a WORK_DIR/run-b
```

프레임마다 난수, 위치, 스위치, 변수, 파티, 화면 상태 등을 한 줄로 기록하고 두 실행을 비교합니다.
다르면 처음 달라진 프레임과 항목을 알려 줍니다.

## 라이선스

GPLv3 이상. 원본은 [EasyRPG Player](https://github.com/EasyRPG/Player)이며 이 저장소의 코드는 그 파생물입니다.
다른 구성 요소는 [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES)를 보세요.
