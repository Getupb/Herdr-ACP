# ACP recipe compatibility audit

This list covers the ten CLI entries which did not have built-in ACP launch recipes in communication preview 13. All ten now have a fixed recipe, but not all have been verified end to end with real accounts. On Windows x64 the test launched a published, versioned executable or npm package in a blank temporary profile and sent only an ACP v1 `initialize` request. No credentials, model prompts, or tool calls were used. A passed handshake verifies the launcher and protocol, not account login or the ability to complete a real task. Herdr still checks the locally installed version when the user confirms a connection.

| CLI | Publisher evidence and launcher | Windows check |
| --- | --- | --- |
| DeepSeek Harness | [DeepSeek Harness ACP](https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/acp/acp/README.md), `dsh --profile acp` | Built in. 0.2.2-rc.5 negotiated ACP v1. |
| Droid | [ACP Registry entry](https://github.com/agentclientprotocol/registry/blob/main/factory-droid/agent.json), `droid exec --output-format acp-daemon` | Built in. Official 1.28.0 Windows executable and npm entry negotiated ACP v1. |
| Kilo | [Kilo CLI docs](https://kilo.ai/docs/code-with-ai/platforms/cli), `kilo acp` | Built in. Published 7.8.40 Windows executable and npm entry negotiated ACP v1. |
| Mastracode | [Mastra ACP server](https://mastra.ai/reference/code-sdk/acp-server), `mastracode --acp` | Built in. 0.51.0 negotiated ACP v1. |
| OMP | [OMP CLI Reference](https://github.com/can1357/oh-my-pi/blob/main/docs/cli-reference.md), `omp acp` | Built in. Checksum-verified [v19.4.8 Windows binary](https://github.com/can1357/oh-my-pi/releases/tag/v19.4.8) negotiated ACP v1. |
| Qwen | [Qwen Code Architecture](https://qwenlm.github.io/qwen-code-docs/en/developers/architecture/), `qwen --acp` | Built in. 0.29.5 negotiated ACP v1. |
| Devin | [Devin’s ACP guide](https://docs.devin.ai/cli/acp/zed), `devin acp` | Built-in native recipe. The official 3000.16.16 distributable could not resolve its config directory in an isolated Windows test; a real local ACP session is required before Herdr saves the connection. |
| Grok Build | [Grok CLI reference](https://docs.grok.com/build/cli/reference), `grok agent stdio` | Built in. Official npm package 1.0.106 negotiated ACP v1 with automatic updates disabled. |
| Hermes | [Hermes ACP guide](https://github.com/NousResearch/hermes-agent/blob/main/website/docs/user-guide/features/acp.md), `hermes acp`; the ACP extra may be required. | Built-in native recipe. A real Windows handshake has not been verified here. Install the upstream ACP extra if required; Herdr will not install the Hermes component automatically. |
| Pi | [ACP Registry Pi adapter](https://github.com/agentclientprotocol/registry/blob/main/pi-acp/agent.json) | Built-in community-adapter recipe. The independently maintained `pi-acp@0.0.35` package passed a Windows ACP v1 handshake. Herdr first looks for an existing adapter. Any new installation requires confirmation, uses that pinned version, and disables npm lifecycle scripts. |
