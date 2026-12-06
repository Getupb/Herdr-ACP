# Herdr ACP illustrated guide

[Back to the README](../README.en.md) · [简体中文](guide.zh-CN.md)

## 1. Start on Windows

[v0.0.1](https://github.com/Getupb/herdr-acp/releases/tag/v0.0.1) is a source release, not a prebuilt installer. Install Git, Node.js, Python 3, `just`, Rust (the toolchain is pinned in `rust-toolchain.toml`), MSVC build tools and Zig 0.16.0. Make the required commands available on your PATH, then run:

```powershell
git clone --branch v0.0.1 --depth 1 https://github.com/Getupb/herdr-acp.git
cd herdr-acp
just build
.\Start-Herdr-ACP.cmd
```

After building, you can double-click `Start-Herdr-ACP.cmd`. It opens the native terminal UI, not a web console. Once you have configured a lead agent, Herdr ACP opens on the `main` tab. Workspaces and the activity list are on the left; Outputs is on the right. On first launch, follow the setup prompts to pick a language, sign in to a CLI, connect an ACP agent and set the lead.

![Figure 1: The main tab with Workspaces, the activity list and Outputs](screenshots/01-main-workspace.png)

## 2. Open Settings

Click **Menu → Settings** in the lower-left corner. Switch settings tabs with `Tab` or the mouse. To change language, open **Language**, select **Simplified Chinese** or **English**, then press `Enter` to apply. Moving the selection alone does not change the language. Status icons, sounds and notifications are also in Settings.

![Figure 2: Open Settings from the bottom-left menu](screenshots/03-settings-menu.png)

## 3. Detect, install and sign in to a CLI

Open **Settings → Connections → 2 CLI**. Entries are grouped as **Signed in**, **Not signed in** and **Not installed**, in alphabetical order within each group.

| Action | How to use it |
| --- | --- |
| `R` Scan CLI | Rescans the current PATH, the user npm command directory, WinGet Links, `~/.local/bin` and known vendor locations. It does not scan entire drives or WSL. |
| `D` Install CLI / Official download | If a CLI is missing and a supported official npm installer is available, confirm to install it. Otherwise, the action opens the vendor’s installation page. Press `R` after installing manually. |
| `S` Sign in / `O` Sign out | When available, opens the vendor’s own terminal or browser flow. Return to Connections to refresh after signing in. Herdr ACP does not store your passwords or tokens on the vendor’s behalf. |
| `U` Instructions | Opens the selected CLI’s documentation when a link is available. |

If a vendor does not expose a detectable sign-in signal, **Not signed in** does not prove you were signed out. Check in the vendor CLI and then refresh Connections.

![Figure 3: The CLI page with sign-in and installation states and contextual actions](screenshots/05-cli-connections.png)

## 4. Connect ACP and set the lead agent

A **CLI** is the command-line tool you install, sign in to and run. **ACP** (Agent Client Protocol) is how Herdr ACP talks to an agent. Some CLIs provide it natively; others need an adapter. **Signing in does not configure ACP.** A CLI without an ACP connection cannot join the team.

1. Open **Settings → Connections → 1 ACP** and press `R` to scan. The list distinguishes native ACP, adapters and entries that are not connected.
2. When available, use `C` **Create ACP** to apply a known configuration. Or press `A` **Add manually** and enter a unique ID, a trusted executable path and a JSON argument array, such as `["--acp"]` or `[]`. If `G` **Agent-assisted** is available, the lead agent can suggest an approach. Confirm to send the request, and confirm again before applying a proposal.
3. Select a configured ACP and press `Enter` **Set main**. The `main` tab uses that default. Codex in the screenshot is an example, not a requirement.

![Figure 4: The ACP page with a lead agent, native connections, adapters and an unconnected entry](screenshots/04-acp-connections.png)

## 5. Start a task, add tabs and find outputs

- Use **Open** in the workspace header to choose a local folder, or **New** to create a workspace. Type a task directly in `main`. The lead can start connected, available agents, delegate work and collect results. Members can also message one another. There is no need to wire them together manually. Simple tasks may be handled by the lead alone; ask for specific collaborators if you want them involved.
- Click **+** on the tab bar and choose an agent or a plain terminal. The new tab uses its own agent without changing the default for `main`. Click **[Model]** at the left edge of the input line to change any model and reasoning options exposed by the current adapter. Use the activity list on the left to jump to the corresponding tab.
- **Outputs** on the right are grouped by conversation turn. Clicking a local item reveals its location rather than running the file. Use **Download** next to eligible cloud outputs. The right sidebar can be collapsed.

Try: **Ask Codex to review this project’s startup flow, ask another connected agent to check it independently, then summarize where they disagree.** Model calls may count toward the corresponding vendor account’s usage limits.

![Figure 5: A separate agent tab alongside main, with its own Model control](screenshots/02-agent-tab.png)

## 6. Change the theme

Open **Settings → Theme → 1 Presets**. Selecting a theme applies it immediately; there is no need to press `Enter`. **Terminal Dark**, **Terminal Light** and **Terminal Blue** cannot be deleted. Use `R` to rename presets or `Del` to delete eligible ones, as indicated in the footer. Use `G` to add a theme preset from a text prompt, then select the saved theme to use it. Open **2 Custom** to upload or remove a background image and set its opacity from `0.1` to `0.9`.

![Figure 6: Terminal Light preset](screenshots/06-terminal-light.png)

![Figure 7: Terminal Blue preset](screenshots/07-terminal-blue.png)

![Figure 8: Strawberry Impression preset](screenshots/08-strawberry.png)

Here are three examples of custom backgrounds.

![Figure 9: Custom background 1](screenshots/09-custom-background-1.png)

![Figure 10: Custom background 2](screenshots/10-custom-background-2.png)

![Figure 11: Custom background 3](screenshots/11-custom-background-3.png)

The screenshots use the Chinese UI. Window titles and personal paths were removed. For additional diagnostic commands, see the [ACP Team extension notes (Chinese)](../extensions/acp-team/README.zh-CN.md).
