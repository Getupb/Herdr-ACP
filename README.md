# Herdr ACP

简体中文 | [English](README.en.md)

## 简介

Herdr ACP 是基于 [Herdr](https://github.com/herdrdev/herdr) 的原生终端工作区。在标签页里直接使用各家的 CLI，通过 ACP 分派任务、交换消息和收回结果，不用在多个终端之间手动转发。

在「设置 → 通信」可以配置阻断、接替、记忆和规则。右侧栏显示通信进度与已登记的输出物，点击文件可在资源管理器中定位。CLI 和 ACP 可手动配置，主题和背景也可自定义。

![六张界面截图轮播：三种自定义背景与终端浅色、终端蓝色、草莓印象](docs/screenshots/themes-carousel.gif)

### ACP 通信流程

```mermaid
flowchart TD
    U["用户在支持团队协作的智能体会话中提交任务"] --> M["主智能体接收任务"]
    M --> Q{"需要分工吗？"}
    Q -->|不需要| D["主智能体直接处理"]
    Q -->|需要| T["Herdr 团队协调器按需启动或复用已接入的 ACP 会话"]
    T -->|经 ACP 派发| A["成员 A 执行子任务"]
    T -->|可并行派发| B["成员 B 执行子任务"]
    A -.->|同级消息| R["协调器转发或暂存"]
    R -.->|交付消息| B
    A -->|返回结果| S["主智能体汇总结果和失败项"]
    B -->|返回结果| S
    D --> F["在当前会话回复用户"]
    S --> F
```

虚线是可选的同级通信，成员无需手动建立连接。普通消息不会启动新任务：忙碌的成员在本轮结束前收取，空闲成员下次接任务时收取。只有已接入且能启动 ACP 会话的成员才能接单。

## 致谢

感谢 [Herdr 的作者与贡献者](https://github.com/herdrdev/herdr/graphs/contributors)，为本项目提供了原生终端工作区的基础。

Herdr ACP 在此基础上加入了多智能体通信。主智能体可以按需分派任务、汇总结果，成员也能互相传递消息，省去用户在多个会话之间来回转述的麻烦。

项目也保留了配置上的自由度：主题可以更换，CLI 和 ACP 接入也可以手动配置，不必局限于预设清单。中国大陆用户可以根据自己的网络和账号条件，把实际可用的 AI 工具集中到同一个工作区管理，也能在日后接入新的工具或适配器。

## 安装

[v0.1.0](https://github.com/Getupb/herdr-acp/releases/tag/v0.1.0) 提供源码，暂不提供预编译安装包。在 Windows 安装 Git、Node.js、Python 3、`just`、Rust（工具链见 `rust-toolchain.toml`）、MSVC 构建工具与 Zig 0.16.0，并将所需命令加入 PATH。然后在 PowerShell 运行：

```powershell
git clone --branch v0.1.0 --depth 1 https://github.com/Getupb/herdr-acp.git
cd herdr-acp
just build
```

## 部署

在构建好的项目根目录运行 `.\Start-Herdr-ACP.cmd`，或双击同名启动器。不需要部署网页服务。

1. 打开 **菜单 → 设置 → 连接 → CLI**，扫描并通过厂商入口登录要用的 CLI。
2. 切换到 **ACP**，接入需要的智能体。可选设为主智能体，也可以不绑定。
3. 启动时只打开普通终端。用标签栏的 **+** 选择智能体，或从操作菜单手动打开 ACP 团队控制台。

## 文档

[中文图文操作说明](docs/guide.zh-CN.md) · [ACP 扩展与诊断](extensions/acp-team/README.zh-CN.md)

## 许可

本项目沿用 [Apache-2.0 许可证](LICENSE)。
