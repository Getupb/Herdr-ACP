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

After building, you can double-click `Start-Herdr-ACP.cmd`. It opens the native terminal UI, not a web console. A fresh session opens one plain terminal. Use **+** to choose an agent or open the team console explicitly. Workspaces and the activity list are on the left; Outputs is on the right. Language and Connections are separate settings and do not open as a startup wizard.

![Figure 1: The main tab with Workspaces, the activity list and Outputs](screenshots/01-main-workspace.png)

## 2. Open Settings

Click **Menu → Settings** in the lower-left corner. Switch settings tabs with `Tab` or the mouse. To change language, open **Language**, select **Simplified Chinese** or **English**, then press `Enter` to apply. Moving the selection alone does not change the language. Open Notifications and use the numbered tabs to manage agent status icons, sound alerts and popup notifications.

![Figure 2: Open Settings from the bottom-left menu](screenshots/03-settings-menu.png)

## 3. Detect, install and sign in to a CLI

Open **Settings → Connections → 2 CLI**. Opening Connections automatically discovers installed CLIs and ACPs and checks supported sign-in status without opening sign-in tabs.

| CLI state | Available actions (plus Esc to close) |
| --- | --- |
| Signed in | U Instructions, O Sign out |
| Installed | U Instructions, S Sign in |
| Not installed | U Instructions, D Official site (opens the website) or D Install (installs the official npm package) |

**Sign in** tests the vendor CLI directly, not its ACP adapter, for up to 10 seconds. Success marks the CLI **Signed in** without opening a tab. A confirmed sign-in requirement opens the vendor CLI; an explicit queue response, timeouts, region restrictions and quota failures are reported separately. When you return to Connections after a manual sign-in, Herdr checks the result once. In Communication, Block and Fallback list only connected, signed-in ACPs. Select replacements in the order they should be tried.

![Figure 3: The CLI page with sign-in and installation states and contextual actions](screenshots/05-cli-connections.png)

## 4. Connect ACP and set the lead agent

A **CLI** is the command-line tool you install, sign in to and run. **ACP** (Agent Client Protocol) is how Herdr ACP talks to an agent. Some CLIs provide it natively; others need an adapter. **Signing in does not configure ACP.** A CLI without an ACP connection cannot join the team.

Open **Settings → Connections → 1 ACP**. The list is discovered automatically; no scan shortcut is needed.

| ACP state | Available actions (plus Esc to close) |
| --- | --- |
| Connected or adapter + signed in | U Instructions, Enter Set main (unless already main) |
| Connected or adapter + unconfirmed | U Instructions |
| Not connected + signed in | U Instructions, Enter Set main, G Agent assist |
| Not connected + installed | U Instructions, G Agent assist |

If setting main also requires connecting a supported ACP recipe, review and confirm it before it is applied. **+** still allows you to choose an agent for a single tab without a default main.

![Figure 4: The ACP page with a lead agent, native connections, adapters and an unconnected entry](screenshots/04-acp-connections.png)

## 5. Start a task, add tabs and find outputs

- Use **Open** to choose a folder or **New** to create a workspace. The `main` tab runs the installed interactive CLI for the selected lead. When Codex is the lead, it can delegate to connected ACP workers in the background and report back in the same CLI.
- Click **+** and choose an agent with an installed CLI or a plain terminal. The new tab does not change the default lead. Use the CLI's native controls, such as `/model` in Codex. Turn-by-turn output collection is not yet available in native CLI tabs.
- **Outputs** on the right are grouped by conversation turn. Clicking a local item reveals its location rather than running the file. Use **Download** next to eligible cloud outputs. The right sidebar can be collapsed.

Try: **Ask Codex to review this project’s startup flow, ask another connected agent to check it independently, then summarize where they disagree.** Model calls may count toward the corresponding vendor account’s usage limits.

![Figure 5: Earlier ACP console layout, shown for reference](screenshots/02-agent-tab.png)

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

[Communication settings](../extensions/acp-team/COMMUNICATION.en.md)
