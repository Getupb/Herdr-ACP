# Herdr ACP

简体中文 | [English](README.en.md)

## 简介 / Introduction

Herdr ACP 是基于 [Herdr](https://github.com/herdrdev/herdr) 的原生终端工作区。通过 ACP，多个智能体可以在同一个终端里组队、分工并互相通信。CLI 登录、模型设置和任务输出各有统一入口，不必来回切工具。欢迎体验！

![Herdr ACP 的 main 工作区、活动列表与输出物栏](docs/screenshots/01-main-workspace.png)

## 鸣谢 / Thanks

我很喜欢 Herdr：它把终端和智能体会话整理得井井有条，界面清爽，切换工作区也很顺手。感谢 [Herdr 的作者与贡献者](https://github.com/herdrdev/herdr/graphs/contributors)，做出了这么好用的工具，也为这个项目打下了基础。

## 安装 / Install

[v0.0.1](https://github.com/Getupb/herdr-acp/releases/tag/v0.0.1) 提供源码，暂不提供预编译安装包。在 Windows 安装 Git、Node.js、Python 3、`just`、Rust（工具链见 `rust-toolchain.toml`）、MSVC 构建工具与 Zig 0.16.0，并将所需命令加入 PATH。然后在 PowerShell 运行：

```powershell
git clone --branch v0.0.1 --depth 1 https://github.com/Getupb/herdr-acp.git
cd herdr-acp
just build
```

## 部署 / Deployment

在构建好的项目根目录运行 `.\Start-Herdr-ACP.cmd`，或双击同名启动器。不需要部署网页服务。

1. 打开 **菜单 → 设置 → 连接 → CLI**，扫描并通过厂商入口登录要用的 CLI。
2. 切到 **ACP**，接入支持的智能体，再选择一个**设为主智能体**。
3. 回到 `main`，输入第一条任务。需要单独和某个智能体对话，可以用标签栏的 **+**。

## 文档 / Docs

[中文图文操作说明](docs/guide.zh-CN.md) · [English illustrated guide](docs/guide.en.md) · [ACP 扩展与诊断](extensions/acp-team/README.zh-CN.md)

## 许可 / License

本项目沿用 [Apache-2.0 许可证](LICENSE)。
