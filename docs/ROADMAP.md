# EoCut — Product roadmap

Goal: build an Android-first editor with the breadth of a modern mobile editor such as CapCut, while keeping EoCut's UI, code, presets and assets original. This is a roadmap, not a claim that every feature already exists.

## Editing foundation

- [x] Rust project model and JSON-based `.eocut` projects.
- [x] Import videos, images and audio through Android's document picker.
- [x] Separate video/image and audio tracks.
- [x] Basic split operation.
- [x] Non-destructive effect and keyframe storage.
- [x] Prompt shortcuts for supported effects and animation presets.
- [x] Looping tween preset for a whole-layer run cycle.
- [ ] Real-time video/audio decoding and preview.
- [ ] Clip blocks with thumbnails, drag/reorder, trim handles, snapping and timeline zoom.
- [ ] Multi-select, copy/paste, undo/redo and autosave.
- [ ] Multiple video, overlay, text, subtitle and audio tracks.
- [ ] Crop, rotate, resize, speed control, reverse and freeze frame.
- [ ] Transitions, masks, chroma key, tracking and stabilization.
- [ ] Color grading, LUTs, curves and adjustable effect parameters.
- [ ] Export profiles, queue, progress, cancellation and hardware encoding.

## Audio and text

- [ ] Waveforms, volume envelopes, fades and audio ducking.
- [ ] Voice recording, noise reduction and voice isolation.
- [ ] Beat markers and beat-synchronized editing.
- [ ] Text layers, titles, animated typography and reusable templates.
- [ ] Speech-to-text captions with editable timing and styles.
- [ ] Text-to-speech and subtitle translation.

## AI editing

- [x] Deterministic prompt interpreter for a small set of local edit commands.
- [x] Prompt action plan uses normal editable project data rather than baking changes into a video.
- [x] Run-cycle tween scaffold (bobbing, sway, rotation and scale pulse).
- [ ] AI provider adapter and secure backend proxy.
- [ ] AI-generated edit plans with a preview/diff and explicit Apply/Undo.
- [ ] "Edit this clip" assistant that can combine timeline, text, audio and effect operations.
- [ ] Auto-cut, silence removal, highlight selection and beat sync.
- [ ] Auto captions, reframing, background/object removal and subject tracking.
- [ ] Image-to-video and text-to-video generation for new poses and animated scenes.
- [ ] Character animation with generated or user-supplied pose frames, not only whole-image movement.

## AI safety and control

The assistant must show the planned changes before applying destructive operations, keep edits non-destructive where possible, and preserve the original imported media. Provider credentials must stay on a server-side proxy and must never be embedded in the APK. Generated media and AI edits must be marked in the project history.

## Performance targets

- Android arm64 as the primary target.
- Keep import and editing responsive on mid-range phones.
- Proxy/preview quality options for slower devices.
- Background rendering with progress reporting and safe cancellation.
- Avoid loading full-resolution source files into memory when a proxy or decoded frame is sufficient.

## Milestone order

1. Make the current Android shell reliable and test the APK on a real device.
2. Build the timeline and playback/export pipeline.
3. Complete core manual editing: text, audio, transitions, speed and keyframes.
4. Add a secure AI provider and previewable prompt-generated edit plans.
5. Add media generation and advanced AI tools.
