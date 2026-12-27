# EoCut

**EoCut** is an open-source, Rust-first video editor project for Android.

The goal is to build a capable mobile editor with a clean dark interface and no paywall on essential editing tools.

## Project status

Early development — foundational architecture only. The editing engine, Android interface, media import, timeline, preview and export are not implemented yet.

## Planned features

- Import videos, images and audio from Android
- Multi-track timeline with trim, split, move and reorder
- Text, overlays, transitions and basic effects
- Preview playback and project autosave
- Export with selectable resolution, frame rate and quality
- Hardware-accelerated processing where supported
- Essential editing features available without a subscription

## Technology direction

- **Rust** for the editing engine and shared application logic
- **Slint** for a Rust-native cross-platform UI, subject to Android integration validation
- **FFmpeg** for media probing, decoding, encoding and muxing, with licensing reviewed before distribution
- Android platform integration for media permissions, file picker and hardware capabilities

The UI framework and media backend are deliberate early choices to validate with a small Android proof of concept before building the full editor.

## Repository layout

```text
crates/
  eocut-core/     Shared editing domain and project model
```

## Build the core crate

```bash
cargo test --workspace
```

## License

License is not selected yet. Do not assume permission to redistribute third-party codecs or assets.
