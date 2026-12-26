# Volo

**Your browser, arranged your way.**

Volo is a new web browser for Windows and Android that is not built on Chromium. Move the home
page widgets wherever you like, repaint the whole thing, and make it look like yours.

![The Volo home page with the Cobalt Flare theme](docs/home.jpg)

## Why try it

- **Arrange your home page.** Drag and resize the clock, search, top sites and bookmarks, freely
  or snapped to a grid. Your layout is saved.
- **Make it your colour.** Cobalt Flare by default, with other themes, your own colours and a
  sunset you can move, resize or switch off.
- **Made to stay out of the way.** Idle tabs go to sleep, and Game mode cuts background work when
  you play.
- **The everyday things.** Tabs across the top or down the side, bookmarks, history, downloads,
  autofill, ad blocking, screenshots and a small always-on-top window.
- **Not Chromium.** The desktop browser runs on [Servo](https://servo.org), a web engine written
  in Rust. The Android app uses GeckoView, the engine behind Firefox.
- **Open source**, under MPL 2.0.

## Before you use it: safety

Volo is **early, experimental software**. Please treat it that way.

- **Do not use it for banking, shopping, email or any account you care about.** The Windows
  browser has **no sandbox**. A hostile web page that breaks the engine could reach your files.
- **Only visit sites you trust**, and keep your main browser for everything else.
- **Keep your own copies** of bookmarks and anything else you would miss.
- **Never ignore a certificate warning.** Volo offers no way past one, on purpose.
- Build it from this repository. Do not run a "Volo" program someone else sends you.

## What does not work yet

- YouTube and other sites that need Media Source Extensions may not play video. DRM video
  (Netflix and similar) does not play.
- No extensions, sync, private window, printing or built-in PDF viewer.
- Downloads do not carry your sign-in, so files behind a login fail.
- Some sites lay out wrongly, because the engine does not support everything they use.
- Typing with an input method (Chinese, Japanese and others) is not supported yet.
- The Android app has **not been tested on a real phone**.

Found something broken? [Open an issue](https://github.com/Starmarine06/volo/issues) with the
address and what you expected.

## Build it

### Windows

You need Rust, the GStreamer 1.22.12 MSVC runtime and devel kit, and LLVM. Set `PKG_CONFIG`,
`PKG_CONFIG_PATH` and `LIBCLANG_PATH`, then:

    cd browser
    cargo build --release -p browser
    .\install.ps1

### Android

You need JDK 17 and the Android SDK.

    cd android
    ./gradlew :app:assembleDebug

## In this repository

- `browser/`: the Windows browser. `patched/` holds Servo crates with local fixes and `diffs/`
  lists the changes.
- `android/`: the Android app.

The embeddable webview library is [vitrella](https://github.com/Starmarine06/vitrella).

## Licence

Mozilla Public License 2.0. See `LICENSE` and `NOTICE.md`.
