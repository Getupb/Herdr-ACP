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

以后可以双击 `Start-Herdr-ACP.cmd` 启动。它打开原生终端，不需要网页控制台。配置好主智能体后，开窗时会进入 `main` 标签页；左侧上方是工作区，下方是活动列表，右侧是输出物。首次使用按引导选择语言、登录 CLI、配置 ACP 和选择主智能体。

![图 1：启动后进入 main，左侧是工作区与活动列表，右侧是输出物栏](screenshots/01-main-workspace.png)

## 2. 打开设置

点击左下角 **菜单 → 设置**，用 `Tab` 或鼠标切换设置选项卡。要切换语言，打开 **语言**，选中 **简体中文** 或 **English**，再按 `Enter` 应用；仅移动选中项不会立即切换。状态图标、声音和通知也在设置中。

![图 2：从左下角菜单打开设置](screenshots/03-settings-menu.png)

## 3. 连接 CLI：检测、安装与登录

在 **设置 → 连接 → 2 CLI** 中查看本机检测到的状态。列表依次显示 **已登录、未登录、未安装**，每组按英文名称排序。

| 操作 | 怎么用 |
| --- | --- |
| `R` 扫描 CLI | 重扫当前终端的 PATH、用户 npm 全局命令目录、WinGet Links、`~/.local/bin` 和已知厂商路径，不扫描整盘或 WSL。 |
| `D` 一键安装 / 官方下载 | 缺少 CLI 且支持官方 npm 安装时，确认后可一键安装；显示「官方下载」时只打开厂商安装页。手动安装后再按 `R`。 |
| `S` 登录 / `O` 退出登录 | 在可用时打开厂商自己的终端或浏览器流程。登录后返回「连接」刷新，Herdr ACP 不代存密码或令牌。 |
| `U` 使用说明 | 打开选中 CLI 的说明（有对应链接时才显示）。 |

若厂商没有提供可识别的登录状态，界面可能显示「未登录」；这不是已退出账号的证明。先在厂商 CLI 内确认登录，再回到连接页刷新。

![图 3：CLI 页区分登录与安装状态，并在底部显示可用操作](screenshots/05-cli-connections.png)

## 4. 接入 ACP 并设置主智能体

**CLI** 是你安装、登录和直接运行的命令行工具。**ACP**（Agent Client Protocol）是 Herdr ACP 与智能体通信的接口：有的 CLI 原生提供，有的需要适配器。**已登录不等于已接入 ACP**；未接入的 CLI 不会自动成为团队成员。

1. 切换到 **设置 → 连接 → 1 ACP**，按 `R` 扫描。列表会显示原生 ACP、适配器或未接入。
2. 如果对应条目有 `C` **一键创建 ACP**，可以用已知配置接入。也可以选 `A` **手动添加**，填写唯一 ID、可信可执行文件路径和 JSON 参数数组，例如 `["--acp"]` 或 `[]`。没有现成方案时，可在出现 `G` **智能体协助** 的条目上让主智能体提出建议；先确认才会发出请求，应用建议前还要再确认。
3. 选中已配置的 ACP，按 `Enter` **设为主智能体**。`main` 使用这个默认选择；Codex 只是图中的示例。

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
