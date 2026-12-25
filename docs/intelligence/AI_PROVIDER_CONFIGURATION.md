# AI providers

1. **Insights → Privacy:** tick *Enable AI*; for anything but a model server on this computer also *Enable external AI*.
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

"Yes" means implemented and tested against mocks. Tool calling is never used. **Anthropic:** base URL `https://api.anthropic.com`. **Gemini:** `https://generativelanguage.googleapis.com`.
