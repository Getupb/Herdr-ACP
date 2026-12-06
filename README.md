# Herdr ACP

简体中文 | [English](README.en.md)

## 简介

Herdr ACP 是基于 [Herdr](https://github.com/herdrdev/herdr) 的原生终端工作区。通过 ACP，多个智能体可以在同一个终端里组队、分工并互相通信。CLI 登录、模型设置和任务输出各有统一入口，不必来回切工具。欢迎体验！

![主题轮播：终端浅色、终端蓝色、草莓印象](docs/screenshots/themes-carousel.gif)

### ACP 通信流程

```mermaid
flowchart TD
    U["用户在 main 提交任务"] --> M["主智能体接收任务"]
    M --> Q{"需要分工吗？"}
    Q -->|不需要| D["主智能体直接处理"]
    Q -->|需要| T["Herdr 团队协调器按需启动或复用已接入的 ACP 会话"]
    T -->|经 ACP 派发| A["成员 A 执行子任务"]
    T -->|可并行派发| B["成员 B 执行子任务"]
    A -.->|同级消息| R["协调器转发或暂存"]
    R -.->|交付消息| B
    A -->|返回结果| S["主智能体汇总结果和失败项"]
    B -->|返回结果| S
    D --> F["在 main 回复用户"]
    S --> F
```

虚线是可选的同级通信，成员无需手动建立连接。普通消息不会启动新任务：忙碌的成员在本轮结束前收取，空闲成员下次接任务时收取。只有已接入且能启动 ACP 会话的成员才能接单。

## 致谢

我很喜欢 Herdr：它把终端和智能体会话整理得井井有条，界面清爽，切换工作区也很顺手。感谢 [Herdr 的作者与贡献者](https://github.com/herdrdev/herdr/graphs/contributors)，做出了这么好用的工具，也为这个项目打下了基础。

## 安装

[v0.0.1](https://github.com/Getupb/herdr-acp/releases/tag/v0.0.1) 提供源码，暂不提供预编译安装包。在 Windows 安装 Git、Node.js、Python 3、`just`、Rust（工具链见 `rust-toolchain.toml`）、MSVC 构建工具与 Zig 0.16.0，并将所需命令加入 PATH。然后在 PowerShell 运行：

```powershell
git clone --branch v0.0.1 --depth 1 https://github.com/Getupb/herdr-acp.git
cd herdr-acp
just build
```

## 部署

在构建好的项目根目录运行 `.\Start-Herdr-ACP.cmd`，或双击同名启动器。不需要部署网页服务。

1. 打开 **菜单 → 设置 → 连接 → CLI**，扫描并通过厂商入口登录要用的 CLI。
2. 切到 **ACP**，接入支持的智能体，再选择一个**设为主智能体**。
3. 回到 `main`，输入第一条任务。需要单独和某个智能体对话，可以用标签栏的 **+**。

## 文档

[中文图文操作说明](docs/guide.zh-CN.md) · [ACP 扩展与诊断](extensions/acp-team/README.zh-CN.md)

## 许可

本项目沿用 [Apache-2.0 许可证](LICENSE)。
