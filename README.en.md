# Herdr ACP

[简体中文](README.md) | English

## Introduction

Herdr ACP is a native terminal workspace built on [Herdr](https://github.com/herdrdev/herdr). ACP lets agents team up, delegate and message one another inside the same terminal. CLI sign-in, model settings and task outputs are easy to find without switching tools. Give it a try!

![Herdr ACP main workspace with the activity list and Outputs sidebar](docs/screenshots/01-main-workspace.png)

## Thanks

I’m a big fan of Herdr. It keeps terminals and agent sessions organized, and switching workspaces feels effortless. Thanks to [Herdr’s authors and contributors](https://github.com/herdrdev/herdr/graphs/contributors) for building such a good tool and giving this project a solid foundation.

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
