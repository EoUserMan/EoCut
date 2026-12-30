# EO AI backend

This server-side adapter calls the OpenAI Responses API with Structured Outputs and returns a validated edit plan. The provider API key never belongs in the Android APK.

## Deploy as a Cloudflare Worker

1. Create a Worker using backend/worker.ts.
2. Add Worker secrets OPENAI_API_KEY and EOCUT_ACCESS_TOKEN.
3. Make EOCUT_ACCESS_TOKEN a long random value of at least 24 characters.
4. Optionally set OPENAI_MODEL. The default is gpt-4o-mini.
5. Deploy the Worker and copy its HTTPS URL.
6. In EoCut's EO AI panel, enter the Worker URL and the same EoCut access token.

The app sends only the prompt and project metadata: clip titles, durations, types and current edit counts. It does not upload source media.

## Supported operation contract

The Worker returns a JSON object with a summary and an actions array. Each action has:
- type: animation, effect or split
- value: an allow-listed preset/effect, or none for split
- intensity: a number from 0 to 1

The app validates operation types again before applying them. Unsupported requests (generated character poses, text-to-video, audio editing, captions, transitions) must be reported as unsupported, not claimed as completed.

## Security

- Never commit API keys or access tokens.
- Use HTTPS.
- Restrict access to the Worker and add rate limiting and usage limits before sharing it.
- This endpoint creates edit plans. Image/video generation requires a separate media-generation provider and rendering pipeline.
