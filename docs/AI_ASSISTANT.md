# EoCut prompt assistant and generative AI design

## Current implementation

The current prompt field calls `eocut_core::interpret_prompt`. It recognizes a small set of Portuguese/English instructions and converts them into normal project operations (effects, animation presets and split). This is local deterministic parsing; it is not an LLM and does not generate pixels, audio or video.

Examples:

- `Faça Baldi correndo estilo tweenslop` → adds the looping `Corrida (Tween)` preset.
- `Coloque tremor e zoom` → adds both animation presets.
- `Preto e branco e aumente o contraste` → applies two non-destructive effects.
- `Divida o último clipe` → splits the last video/image clip.

The run preset animates the entire imported layer using position, rotation and scale keyframes. It cannot invent new leg poses from one still image.

## Target AI workflow

1. The user writes an instruction in natural language and chooses a clip or the whole project.
2. The AI receives a reduced project description, available media metadata, selected clip and supported tool schema.
3. The provider returns a structured `EditPlan`, never arbitrary code.
4. EoCut validates every operation, timing value, asset reference and resource limit.
5. The app displays a readable preview of the changes: affected clips, tracks, duration and generated assets/cost estimates when available.
6. The user applies the plan. Every change is stored as an editable operation and can be undone.
7. Generated media is downloaded through the app's storage flow and linked to the project.

## Provider boundary

The Android app must not store an AI provider secret. It should call an EoCut-owned or user-configured backend endpoint. That backend authenticates the user, stores provider credentials securely, applies rate limits and returns a versioned JSON edit plan. The app should support more than one provider behind the same contract.

No backend URL, model, API key or provider credentials are configured in this repository yet. The current prompt assistant therefore only runs local shortcuts.

## Example target plan

A future backend could interpret "faça o Baldi correr em estilo tweenslop, com zoom de câmera e tremor" as a plan containing:

- A looped run animation on the selected character layer.
- A slight camera zoom and rhythmic camera shake.
- Optional generated pose frames or an image-to-video asset if the user asks for real limb movement.
- A preview and explicit confirmation before the plan is applied.

A one-image tween and a generated multi-pose animation are different operations and must be presented honestly.
