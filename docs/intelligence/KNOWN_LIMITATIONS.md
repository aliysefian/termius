# Known limitations

- Adapters are tested against mock servers only. The Anthropic and Gemini formats were written without re-reading their current documentation (it could not be fetched); try them before relying on them.
- No Azure OpenAI adapter.
- "Test" lists models. A provider with no model list reports a failure although requests may work; type the model ID by hand.
- Plain HTTP works only to this computer, so a Sub2API or Ollama on your LAN needs HTTPS or an SSH tunnel (which SSHVault can provide).
- A tunnel to a remote model server looks local: with provider type Ollama, vLLM and similar on `127.0.0.1`, data leaves through the tunnel without the External AI switch.
- Ollama cloud models are recognised only by a name ending in `cloud`.
- External requests use the system proxy.
- Selected hosts are read over SSH; a check in progress is not cancelled by switching Intelligence off.
- One reading per host: rates such as CPU can be blank on the first check. Check again.
- Readings are Linux-only.
- Token budget counts only reported usage.
- English only, apart from the rail label.
- See `PRIVACY_GUARANTEES.md` and `CROSS_PLATFORM_SECURITY.md`.
