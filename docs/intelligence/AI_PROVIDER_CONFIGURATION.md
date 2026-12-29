# AI providers

1. **Settings → Integrations → AI assistant**, or **Insights → Privacy:** tick *Enable AI*; for anything but a model server on this computer also *Enable external AI*.
2. **Providers → Add provider:** type, base URL, API key, model. *Test and list models* saves first.
3. **Overview:** check hosts. **AI Assistant:** choose a question, *Review what would be sent*, *Approve and send*.

To switch AI off, untick *Enable AI*. This cancels anything running. Local health checks keep working. Deleting a provider deletes its key.

| Type | API mode | Model list | Streaming | Usage |
|---|---|---|---|---|
| OpenAI | OpenAI-compatible | yes | yes | requested |
| Sub2API, OpenRouter, DeepSeek, Groq, Mistral, LiteLLM, custom | OpenAI-compatible | if offered | yes | if reported |
| Ollama, LM Studio, vLLM, llama.cpp | OpenAI-compatible | if offered | yes | if reported |
| Anthropic | Anthropic | yes | yes | yes |
| Gemini | Gemini | yes | yes | yes |
| Azure OpenAI | not supported | | | |

"Yes" means implemented and tested against mocks; the OpenAI-compatible and Anthropic formats were also run against a real llama.cpp server. Token counts are requested from every type except Mistral, which sends them anyway, and custom. Tool calling is never used. **Anthropic:** base URL `https://api.anthropic.com`. **Gemini:** `https://generativelanguage.googleapis.com`.

## If the test fails

| Message | Meaning |
|---|---|
| rejected the API key | HTTP 401. Check the key. |
| refused access (HTTP 403) | The key lacks permission, or the provider blocks your network or country. Anthropic, Gemini, Groq and OpenRouter answer like this before looking at the key. |
| does not know that model or endpoint | HTTP 404. Check the base URL, or type the model ID if there is no model list. |
| reached the answer limit before writing any answer | A model that thinks first used up the limit. Raise *Maximum answer tokens*. |
| could not connect | Wrong address, no network, or a certificate that is not trusted. |
