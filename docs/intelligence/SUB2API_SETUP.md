# Sub2API

> **Not in released versions.** AI and MCP are held back until they have been tried against real providers and clients and independently reviewed. They exist only in builds made with `--features ai-preview`; elsewhere the switches are absent and the commands refuse.

1. Add a provider of type **Sub2API**. Base URL: your instance, e.g. `https://sub2api.example.com` (with or without `/v1`).
2. API mode: *OpenAI compatible* (`/v1/chat/completions`), or *Anthropic* (`/v1/messages`) if your key's group serves Claude.
3. Paste the API key, then *Test and list models*. If your deployment has no model list, type the model ID.

A self-hosted gateway is **not** private by itself: it may forward requests to outside providers, so SSHVault treats it as external. Not yet tried against a live instance. ChatGPT session cookies are not supported.
