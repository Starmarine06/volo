# Volo

A fast, very customisable web browser that is not built on Chromium.

**Early work in progress. Do not use it for banking or other sensitive accounts.** The Windows
browser has no sandbox yet, so a bug in the engine could let a web page read your files.

- `browser/`: the Windows browser, built on Servo 0.9. `patched/` holds Servo crates with local
  fixes and `diffs/` lists the changes.
- `android/`: the Android app, built on GeckoView. It has not been tested on a phone yet.

The embeddable webview library lives in its own repository:
[vitrella](https://github.com/Starmarine06/vitrella).

## Build the Windows browser

You need Rust, the GStreamer 1.22.12 MSVC runtime and devel kit, and LLVM. Set `PKG_CONFIG`,
`PKG_CONFIG_PATH` and `LIBCLANG_PATH`, then:

    cd browser
    cargo build --release -p browser
    .\install.ps1

## Build the Android app

You need JDK 17 and the Android SDK.

    cd android
    ./gradlew :app:assembleDebug

## Licence

Mozilla Public License 2.0. See `LICENSE` and `NOTICE.md`.
