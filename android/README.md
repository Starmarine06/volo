# Volo for Android

Early and experimental: not ready for release.

## Layout

- `../core/`: the Rust core. Start page, bar, tab and settings screens (`src/*.html`), commands and
  everything remembered. Address-bar rules come from the desktop browser's `omnibox.rs`.
- `app/.../MainActivity.java`: Android and GeckoView glue only.
- `app/src/main/assets/zapper/`: built-in extension that removes parts of pages.

## Build

Needs the Android SDK, NDK 30, JDK 21 and Rust with the Android targets.

- Phone: `.\build.ps1` (add `-Release` for the faster build, signed with the debug key)
- Emulator: `.\build.ps1 -Abi x86_64`
- Tests: `cargo test --manifest-path ../core/Cargo.toml`

## Checked on an emulator only

Browsing and search, tabs and their restore after the app is killed, private tabs (cookie gone after
closing the last one, nothing saved), settings, removing parts of a page, splash screen, the bar
shrinking on scroll, "Keep it small until tapped", and a Chrome Web Store address leading to a
Firefox add-on search. uBlock Origin install was checked on an earlier build only.

## Not checked

A real phone, installing an extension on the current build, Edge Add-ons redirect, turning
"Hide site lookups" or tracker blocking off, links that open new windows, video, sign-ins.

## Limits

- Chrome and Edge store packages cannot be installed: GeckoView takes Mozilla-signed add-ons only.
- A provider can still see which servers are contacted; only a VPN or Tor hides that.
- A blocked page shows nothing. Element removal cannot reach inside embedded frames.

## Not built

Bookmarks, extension popups and options, downloads, file upload, site permission prompts, page
dialogs, fullscreen video, release signing key, app icon.
