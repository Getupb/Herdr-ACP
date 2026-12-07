# Herdr ACP Team: Extension and Diagnostics

On Windows, use the complete package produced by just build. Keep the conpty directory beside herdr.exe: copying only the executable can break Enter in some terminals.

[简体中文](README.zh-CN.md)

Herdr ACP Team runs inside the native Herdr terminal. Launch `Start-Herdr-ACP.cmd` from the repository root to open or focus the team console. You can also use **Open ACP Team Console** from the action menu, or run `Start-Herdr-ACP.cmd team` when Herdr is already running. If an old pane still shows the legacy `acp>` prompt, exit that pane normally and reopen the console.

## Build and first run

On Windows, follow the [installation prerequisites](../../README.en.md#install), run `just build`, then launch `Start-Herdr-ACP.cmd`. The launcher registers the bundled extension for fresh configurations. In **Menu → Settings → Connections**, install and sign in to the CLI you want to use, then connect its ACP entry. Fresh sessions start with one plain terminal and no automatically assigned main agent. Use **+** to pick an agent for a tab, or explicitly choose **Set main** if you want a saved default. **X** clears the selected main in Connections.

## CLI and ACP connections

- **CLI** groups tools by sign-in and installation status. Opening Connections automatically detects local tools and reads supported vendor status; it never starts a model turn. Use **Refresh (R)** on a selected installed entry to check again. If its vendor cannot report a definitive state and a known ACP entry is available, Herdr may send one short test reply request without project context. This tests provider access, not the identity of the signed-in account. If inconclusive, Herdr offers the vendor sign-in flow when available. Use the provider CLI or browser to complete authentication; Herdr does not store your credentials.
- Automatic CLI discovery checks the current PATH, npm global command directories, WinGet links, the user's `.local/bin`, and known vendor installation paths. It does not search the entire drive or WSL or send a model prompt.
- **Official download / one-click install (D)** can install a supported official npm package after confirmation. Other entries open their official installation instructions. Scan again after installing.
- **ACP** distinguishes native ACP entries, separate adapters, and unconfigured connections. Select an entry and press **G** to review the known setup recipe, if available; no model is needed for this. Otherwise you can ask a configured lead for a setup suggestion, or add the ACP manually. **Set main** on a signed-in but unconnected CLI can review the known local recipe and connect it in the same operation. No adapter is installed or enabled on your behalf before confirmation. **Docs** opens the vendor documentation, or the ACP protocol guide for a custom entry.
- **Add manually:** Enter a unique ID, an absolute executable path, and a JSON array of arguments, such as `["--acp"]` or `[]`. Use only trusted executables. An ACP handshake is not a sign-in check and does not establish that a prompt can run.

## Lead agent and team messaging

The lead can answer directly or start connected members on demand, dispatch independent tasks in parallel, and summarize results. Members can also delegate to peers or leave notes for other active sessions. An idle member receives queued notes the next time it takes a task. A plain CLI without a working ACP entry cannot receive team assignments. Provider permission prompts still apply, and running tasks may consume provider quota.

Use **[Model]** at the left of the input line to change settings for the current tab. **Connections** lets you set or clear an optional default lead and prefer higher reasoning where the adapter supports it. [Communication settings](COMMUNICATION.en.md) include Block, Failover, Memory and Rules, and work without binding a main agent. In **Settings → Language**, select a language and press **Enter** to apply it. Changing the display language does not change the agent, model, or reasoning level.

## Diagnostics

- `Start-Herdr-ACP.cmd tui` opens regular Herdr. `Start-Herdr-ACP.cmd console` opens the team console in the current terminal for debugging.
- `/status` shows the current team and recent dispatch outcomes. `/help` lists commands, including discovery, probing, registration, and manual sessions. Use `/quit` to leave the console.
- `/options` lists model and reasoning options. Use `/set <option-id> <value>` to change a session option or `/strong` to select a supported higher reasoning level. These do not change global provider settings. Check `/options` again after reconnecting.
- `/compose` begins multiline input; `/send` submits it and `/cancel` discards it.
- A detected executable or configured adapter does not mean the provider is signed in. Existing independent terminal or web sessions are not taken over. Herdr's Grouped and Priority sidebar modes are sorting options, not team permissions.
- To test startup, delegation, peer messaging, and session options without model calls, run:

  ```powershell
  node --test extensions/acp-team/team.test.mjs extensions/acp-team/terminal.test.mjs
  ```

See the [illustrated walkthrough](../../docs/guide.en.md) for the full setup.
