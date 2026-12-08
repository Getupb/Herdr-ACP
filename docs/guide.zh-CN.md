# Herdr ACP 图文操作说明

[返回 README](../README.md) · [English guide](guide.en.md)

## 1. 在 Windows 上启动

[v0.0.1](https://github.com/Getupb/herdr-acp/releases/tag/v0.0.1) 是源码发布，不含预编译安装包。准备 Git、Node.js、Python 3、`just`、Rust（`rust-toolchain.toml` 指定工具链）、MSVC 构建工具和 Zig 0.16.0。把所需命令加入 PATH，再在 PowerShell 里运行：

```powershell
git clone --branch v0.0.1 --depth 1 https://github.com/Getupb/herdr-acp.git
cd herdr-acp
just build
.\Start-Herdr-ACP.cmd
```

以后可双击 Start-Herdr-ACP.cmd。新会话只打开普通终端「1」，不自动运行智能体。可用标签栏的 + 选择智能体。左侧是工作区和活动列表，右侧是输出物与通信状态。语言和连接都是独立设置，不会在启动时弹出引导。

![图 1：手动打开团队控制台后进入 main，左侧是工作区与活动列表，右侧是输出物栏](screenshots/01-main-workspace.png)

## 2. 打开设置

点击左下角 **菜单 → 设置**，用 `Tab` 或鼠标切换设置选项卡。要切换语言，打开 **语言**，选中 **简体中文** 或 **English**，再按 `Enter` 应用；仅移动选中项不会立即切换。在「通知」中，用数字键或鼠标切换「1 智能体状态图标」「2 声音提醒」「3 弹窗通知」。

![图 2：从左下角菜单打开设置](screenshots/03-settings-menu.png)

## 3. 连接 CLI：检测、安装与登录

进入 **菜单 → 设置 → 连接 → 2 CLI**。打开连接时自动检测本机 CLI、ACP 和可确认的登录状态，不会自动弹出登录页。

| CLI 状态 | 底部操作（均可按 Esc 关闭） |
| --- | --- |
| 已登录 | U 使用说明、O 退出登录 |
| 已安装 | U 使用说明、S 登录 |
| 未安装 | U 使用说明、D 官网（只打开官网）或 D 安装（用 npm 安装官方包） |

「登录」直接测试原生 CLI，不走 ACP，最多等待 10 秒。收到正确回复后标记「已登录」，不打开新标签页；确认未登录才打开原生 CLI，CLI 有明确的排队反馈时提示「模型正在排队」；没有反馈时不把普通超时当成排队。地区受限、额度不足等分别提示。手动登录后重新打开「连接」会复测一次。「通信」的阻断和接替只列出已接入且已登录的 ACP；按顺序点选即可设置接替者。

![图 3：CLI 页区分登录与安装状态，并在底部显示可用操作](screenshots/05-cli-connections.png)

## 4. 接入 ACP 并设置主智能体

**CLI** 是你安装、登录和直接运行的命令行工具。**ACP**（Agent Client Protocol）是 Herdr ACP 与智能体通信的接口：有的 CLI 原生提供，有的需要适配器。**已登录不等于已接入 ACP**；未接入的 CLI 不会自动成为团队成员。

打开 **菜单 → 设置 → 连接 → 1 ACP** 即自动扫描，不需要手动扫描。

| ACP 状态 | 底部操作（均可按 Esc 关闭） |
| --- | --- |
| 已接 ACP 或适配器，已登录 | U 使用说明、Enter 设为主智能体（已经是主智能体时不显示） |
| 已接 ACP 或适配器，待确认 | U 使用说明 |
| 未接入，已登录 | U 使用说明、Enter 设为主智能体、G 智能体协助 |
| 未接入，已安装 | U 使用说明、G 智能体协助 |

尚未接入时，如果有可信的接入方案，先审阅并确认，再接入并设为主智能体。也可以用标签栏的 **+** 单独为标签页选择智能体，不必设置默认项。

![图 4：ACP 页显示主智能体、原生 ACP、适配器和未接入状态](screenshots/04-acp-connections.png)

## 5. 开始任务、添加标签页和找输出物

- 点击 **打开** 选择目录，或点击 **新建** 创建工作区。`main` 直接运行主智能体已安装的交互式 CLI。以 Codex 为主智能体时，已连接的 ACP 成员可在后台协作，结果回到同一个 CLI。
- 点击标签栏的 **+**，选择已安装 CLI 的智能体或普通终端。新标签不改变主智能体设置。模型和推理强度使用各 CLI 自带的入口，例如 Codex 的 `/model`。原生 CLI 标签页目前不支持按轮次收集输出物。
- 右侧 **输出物** 按对话轮次归类。点击本地文件可打开其所在位置，不会执行该文件；有可下载的云端条目时，使用它旁边的 **下载**。右栏可收起。

试一句：**让 Codex 先检查这个项目的启动流程，再请另一个已接入的智能体独立复核，最后汇总差异。** 实际调用可能使用对应厂商的账号额度。

![图 5：早期 ACP 控制台布局，仅供参考](screenshots/02-agent-tab.png)

## 6. 更换主题

打开 **设置 → 主题 → 1 预设**，选中主题即切换，不必按 `Enter`。内置 **终端深色、终端浅色、终端蓝色** 不可删除；其他预设可用 `R` 重命名或 `Del` 删除（以当前行底部按钮为准）。`G` **智能体协助** 可根据提示词添加主题预设，保存后可单独选用。打开 **2 自定义** 可以上传或移除背景图，并将透明度调到 `0.1`–`0.9`。

![图 6：终端浅色预设](screenshots/06-terminal-light.png)

![图 7：终端蓝色预设](screenshots/07-terminal-blue.png)

![图 8：草莓印象预设](screenshots/08-strawberry.png)

以下是三种自定义背景示例。

![图 9：自定义背景 1](screenshots/09-custom-background-1.png)

![图 10：自定义背景 2](screenshots/10-custom-background-2.png)

![图 11：自定义背景 3](screenshots/11-custom-background-3.png)

截图来自中文界面，窗口标题与个人目录路径已移除。更多调试入口见 [ACP Team 扩展说明](../extensions/acp-team/README.zh-CN.md)。

[通信设置](../extensions/acp-team/COMMUNICATION.zh-CN.md)
