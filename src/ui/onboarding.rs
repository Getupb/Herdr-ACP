use ratatui::layout::Rect;

use crate::i18n::tr;

pub(crate) const ONBOARDING_TITLE: &str = "  herdr";
pub(crate) const ONBOARDING_HELP_LABEL: &str = "?";

pub(crate) fn onboarding_subtitle() -> &'static str {
    tr(
        "  terminal workspace manager for coding agents",
        "  面向编程智能体的终端工作区",
    )
}

pub(crate) fn onboarding_description() -> [&'static str; 3] {
    [
        tr(
            "  this is a mouse-first terminal.",
            "  这个终端可以用鼠标操作。",
        ),
        tr(
            "  click the sidebar to switch workspaces, drag pane",
            "  单击侧栏切换工作区，拖动窗格边框调整大小，",
        ),
        tr(
            "  borders to resize, right-click for context menus.",
            "  单击右键打开快捷菜单。",
        ),
    ]
}

pub(crate) fn onboarding_prefix_suffix() -> &'static str {
    tr(" enters prefix mode · ", " 进入前缀模式；")
}

pub(crate) fn onboarding_help_suffix() -> &'static str {
    tr(" shows keybinds and settings", " 查看快捷键和设置")
}

pub(crate) fn onboarding_next() -> &'static str {
    tr(
        "  next: install optional agent integrations for more reliable state",
        "  下一步：可选安装智能体集成，让状态显示更准确。",
    )
}

pub(crate) fn onboarding_welcome_continue_rect(area: Rect) -> Rect {
    super::widgets::continue_button_rect(area)
}
