# Herdr ACP Team: Extension and Diagnostics

[简体中文](README.zh-CN.md)

Herdr ACP Team runs inside the native Herdr terminal. Launch `Start-Herdr-ACP.cmd` from the repository root to open or focus the team console. You can also use **Open ACP Team Console** from the action menu, or run `Start-Herdr-ACP.cmd team` when Herdr is already running. If an old pane still shows the legacy `acp>` prompt, exit that pane normally and reopen the console.

## Build and first run

On Windows, follow the [installation prerequisites](../../README.en.md#install), run `just build`, then launch `Start-Herdr-ACP.cmd`. The launcher registers the bundled extension for fresh configurations. In **Menu → Settings → Connections**, install and sign in to the CLI you want to use, connect its ACP entry, then select **Set main**. The `main` tab opens the selected lead. The **+** button can open another agent or a plain terminal without changing the default.

## CLI and ACP connections

- **CLI** lists tools by sign-in and installation status. A tool that cannot report its sign-in state may appear under **Not signed in**; check the details before assuming you are signed out. Sign in or out through the provider's own flow, then reopen **Connections** to refresh the status. Herdr does not store your provider credentials.
- **Scan CLI (R)** checks the current PATH, npm global command directories, WinGet links, the user's `.local/bin`, and known vendor installation paths. It does not search the entire drive or WSL or send a model prompt.
- **Official download / one-click install (D)** can install a supported official npm package after confirmation. Other entries open their official installation instructions. Scan again after installing.
- **ACP** lists detected CLI tools and distinguishes a native ACP entry, an adapter, and an unconfigured connection. Use a known configuration to create a connection or ask the lead agent to suggest one. Agent suggestions require confirmation before Herdr applies them.
- **Add manually:** Enter a unique ID, an absolute executable path, and a JSON array of arguments, such as `["--acp"]` or `[]`. Use only trusted executables. An ACP handshake is not a sign-in check and does not establish that a prompt can run.

## Lead agent and team messaging

The lead can answer directly or start connected members on demand, dispatch independent tasks in parallel, and summarize results. Members can also delegate to peers or leave notes for other active sessions. An idle member receives queued notes the next time it takes a task. A plain CLI without a working ACP entry cannot receive team assignments. Provider permission prompts still apply, and running tasks may consume provider quota.

Use **[Model]** at the left of the input line to change settings for the current tab. **Connections** lets you change the default lead or prefer higher reasoning in new sessions where the adapter supports it. In **Settings → Language**, select a language and press **Enter** to apply it. Changing the display language does not change the agent, model, or reasoning level.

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
