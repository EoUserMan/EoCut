# EoCut

**EoCut** is a Rust-first video editor project for Android, created by EoUser.

The project aims to provide a capable mobile editing workflow without putting essential tools behind a subscription.

## Current milestone: 0.1.0 foundation

Implemented in this repository:
- Rust workspace with a reusable editing-project core.
- Slint-based dark editor interface.
- Android NativeActivity packaging configuration for arm64.
- Android document picker supports selecting multiple video, image and audio files.
- Selected files are copied into the app's private import folder.
- Android metadata probing reads duration for supported video and audio files; five seconds is a fallback if duration metadata is unavailable.
- Video and image clips are routed to the video track, and audio clips to a separate audio track.
- The editor displays live media and track counts.
- Non-destructive project data for effects and animation keyframes.
- Split-last-clip operation.
- Save project as a JSON-based .eocut document.
- GitHub Actions workflow to build an arm64 APK artifact.

## Important current limitations

This is an early functional foundation, not a complete CapCut replacement yet:
- The timeline currently shows track summaries rather than fully interactive clip blocks with thumbnails and drag handles.
- The preview does not decode or play imported media yet.
- Effect and animation settings are stored non-destructively in the project model, but are not rendered into pixels yet.
- Text layers, audio mixing, thumbnails, waveform generation, undo/redo, and final export are not implemented yet.
- The Android build workflow must complete successfully and the APK must be tested on a physical device before a release can be called working.

## Technology

- **Rust** — project model and application logic.
- **Slint 1.19** — native user interface.
- **Android NativeActivity** — Android runtime integration.
- **Android Storage Access Framework** — user-selected media import without broad storage access.
- **FFmpeg** — planned for probing, decoding, effects processing and export; not yet linked.

## Build and test the Rust workspace

~~~bash
cargo fmt --all
cargo test -p eocut-core
cargo run -p eocut-app
~~~

## Build the Android APK

The GitHub Actions workflow .github/workflows/android.yml builds an arm64 APK and uploads it as an artifact.

For a local build, install the Android SDK/NDK, add the aarch64-linux-android Rust target, install cargo-apk2, then run:

~~~bash
cd crates/eocut-app
cargo apk2 build --target aarch64-linux-android --lib --release
~~~

## Project format

Projects are saved as readable JSON with the .eocut extension. The format stores project settings, tracks, clips, effects and animation keyframes.

## License

The project license has not been selected yet. Third-party libraries, codecs and media assets must keep their respective licenses.
