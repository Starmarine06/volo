# Third-party notices

The code in this repository is licensed under the Mozilla Public License 2.0 (see `LICENSE`).
Third-party code kept here keeps its own licence, listed below.

## Servo 0.9.0 crates (`browser/patched/`)

Ten crates are copies of the Servo 0.9.0 release, with changes. Each crate's `Cargo.toml`
declares `MPL-2.0`. Most source files carry the MPL-2.0 header and no copyright line. Upstream
crates.io packages carry no LICENSE file, so the `LICENSE` in the root applies to these
copies. Copyright belongs to the Servo project contributors, as recorded in the upstream
commit history.

Upstream source: https://github.com/servo/servo at commit `d3c09dcb1e33f1106af961a2bb2e9db953b1edf8`.

| Crate | Upstream path |
|---|---|
| servo | components/servo |
| servo-constellation | components/constellation |
| servo-constellation-traits | components/shared/constellation |
| servo-layout | components/layout |
| servo-media-gstreamer | components/media/backends/gstreamer |
| servo-media-player | components/media/player |
| servo-net | components/net |
| servo-net-traits | components/shared/net |
| servo-script | components/script |
| servo-storage | components/storage |

Each change made to these crates is recorded as a patch in `browser/diffs/`.

## Android (`android/`)

The Gradle wrapper is licensed under Apache-2.0 (`android/LICENSE-APACHE-2.0`). GeckoView
(MPL-2.0) and other libraries are downloaded at build time.

## Test certificates

`browser/patched/servo-net/tests/` holds Servo's public test certificate and key. The crate
compiles them in. They protect nothing.

## Other dependencies

Crates from crates.io are downloaded at build time. Their licences are in their own packages.
