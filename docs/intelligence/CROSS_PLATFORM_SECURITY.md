# Platform security

**No platform has OS-level isolation between the AI code and the rest of the app.** It runs in the same process. The guarantee is that the code has no route to credentials and sends only typed data; it does not survive arbitrary code execution inside SSHVault.

Because a model receives no tools and no code, that code-level boundary was judged acceptable for this release. It is **not** sufficient for MCP or agent access, which is why neither is implemented.

| | Linux | Windows | macOS |
|---|---|---|---|
| Built and tested | Yes | **Not yet** (CI will on push) | **Not yet** |
| Provider key store | Secret Service | Credential Manager | Keychain |
| Who else can read the key | Usually any process of your user while the keyring is unlocked | Any process of your user | Other apps are prompted |
| Intelligence isolation | Code only | Code only | Code only |

The "who else" row describes the usual behaviour of these stores; it was not tested here.
