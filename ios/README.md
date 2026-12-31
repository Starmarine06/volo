# Volo for iPhone and iPad

Early and experimental: not ready for release. It shares its core (`../core/`) with Android.

Apple requires browsers to use WebKit (outside the EU and Japan), so this cannot run GeckoView.

## Different from Android

- No browser extensions yet. "Remove part of a page" and tracker blocking are built in.
- No "Hide site lookups" setting: WebKit does not let an app choose how names are looked up.
- Tracker blocking uses a short built-in list, and WebKit reports no count.

## Build (needs a Mac)

    cargo build --release --manifest-path ../core/Cargo.toml --target aarch64-apple-ios-sim
    xcodegen && open Volo.xcodeproj

Without a Mac, the `ios` workflow builds it, takes simulator screenshots and produces an unsigned
IPA. Installing that on an iPhone needs signing with an Apple ID.
