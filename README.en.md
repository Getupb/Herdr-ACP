# Herdr ACP

[简体中文](README.md) | English

## Introduction

Herdr ACP is a native terminal workspace built on [Herdr](https://github.com/herdrdev/herdr). ACP lets agents team up, delegate and message one another inside the same terminal. CLI sign-in, model settings and task outputs are easy to find without switching tools. Give it a try!

![Theme carousel: Terminal Light, Terminal Blue, and Strawberry](docs/screenshots/themes-carousel.gif)

### ACP communication flow

```mermaid
flowchart TD
    U["User submits a task in main"] --> M["Lead agent receives the task"]
    M --> Q{"Delegate?"}
    Q -->|No| D["Lead agent handles the task"]
    Q -->|Yes| T["Herdr team coordinator starts or reuses connected ACP sessions"]
    T -->|Dispatch over ACP| A["Worker A runs a subtask"]
    T -->|Can run in parallel| B["Worker B runs a subtask"]
    A -.->|Peer message| R["Coordinator relays or queues"]
    R -.->|Deliver message| B
    A -->|Return result| S["Lead agent summarizes results and failures"]
    B -->|Return result| S
    D --> F["Reply to the user in main"]
    S --> F
```

Dashed arrows show optional peer messaging. Workers do not need to set up links manually. A message does not start a new task: busy workers receive it before finishing their current turn, while idle workers receive it when they next take a task. Only agents with a working ACP connection can accept assignments.

## Thanks

Thanks to [Herdr’s authors and contributors](https://github.com/herdrdev/herdr/graphs/contributors) for building the native terminal workspace this project is based on.

Herdr ACP adds multi-agent communication. The lead agent can delegate tasks and collect results as needed, and team members can message one another. Users no longer have to relay messages between sessions themselves.

The workspace remains flexible: users can change themes and configure CLI and ACP connections manually instead of relying on the built-in list. Users in mainland China can manage the AI tools available to them in one workspace, based on their network access and accounts, and add new tools or adapters later.

## Install

[v0.0.1](https://github.com/Getupb/herdr-acp/releases/tag/v0.0.1) is a source release, not a prebuilt installer. On Windows, install Git, Node.js, Python 3, `just`, Rust (see `rust-toolchain.toml`), MSVC build tools and Zig 0.16.0. Put the required commands on your PATH, then run in PowerShell:

```powershell
git clone --branch v0.0.1 --depth 1 https://github.com/Getupb/herdr-acp.git
cd herdr-acp
just build
```

## Deployment

After building, run `.\Start-Herdr-ACP.cmd` from the project directory, or double-click the launcher. No web service is needed.

1. Open **Menu → Settings → Connections → CLI**. Scan and sign in through the vendor’s flow.
2. Switch to **ACP**, connect supported agents and choose one with **Set main**.
3. Return to `main` and enter your first task. Use **+** on the tab bar to talk with a specific agent in its own tab.

## Docs

[English illustrated guide](docs/guide.en.md) · [中文图文操作说明](docs/guide.zh-CN.md) · [ACP extension and diagnostics (Chinese)](extensions/acp-team/README.zh-CN.md)

## License

Distributed under the [Apache-2.0 license](LICENSE).
