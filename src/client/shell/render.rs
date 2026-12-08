use super::*;
use crate::i18n::tr;

#[path = "../shell/overlays.rs"]
mod overlays;
#[path = "../shell/sidebar.rs"]
pub(in crate::client::shell) mod sidebar;
#[path = "../shell/tabs.rs"]
mod tabs;

pub(super) use super::agent_sidebar::{ordered_agent_pane_ids, render_agent_panel};
pub(super) use super::aggregate_navigation::navigator_rows as client_navigator_rows;
#[cfg(test)]
pub(super) use crate::ui::chrome_modal_palette;
pub(super) use overlays::{render_client_overlay, render_context_menu, render_global_menu};
pub(super) use sidebar::{render_collapsed_sidebar, render_sidebar, workspace_entries};
pub(super) use tabs::{render_tab_bar, tab_bar_status_width};

pub(in crate::client::shell) fn render_sidebar_background(
    buffer: &mut Buffer,
    area: Rect,
    palette: &Palette,
) {
    buffer.set_style(area, Style::default().bg(palette.sidebar_bg));
    let separator_x = area.right().saturating_sub(1);
    for y in area.y..area.bottom() {
        if let Some(cell) = buffer.cell_mut((separator_x, y)) {
            cell.set_symbol("│");
            cell.set_style(Style::default().fg(palette.surface_dim));
        }
    }
}

// Clear the columns reserved by layout after both sidebar renderers. Row
// highlights and wide-character continuation flags must not leak across them.
pub(super) fn paint_pane_gutters(
    buffer: &mut Buffer,
    layout: &ClientShellLayout,
    palette: &Palette,
) {
    if !layout.mobile_header.is_empty() {
        return;
    }
    let left = (!layout.sidebar.is_empty()).then(|| layout.sidebar.right() - 1);
    let right = layout.pane_surface.right();
    let right = (right < buffer.area.right()).then_some(right);
    for x in [left, right].into_iter().flatten() {
        for y in buffer.area.y..buffer.area.bottom() {
            if let Some(cell) = buffer.cell_mut((x, y)) {
                cell.reset();
                cell.set_style(Style::default().bg(palette.panel_bg));
            }
        }
    }
}

pub(super) fn render_mode_bar(
    buffer: &mut Buffer,
    pane_area: Rect,
    mode: ClientShellMode,
    copy_mode: Option<&ClientCopyModeState>,
    endpoint_error: Option<&str>,
    update_available: bool,
    keybinds: &LiveKeybindConfig,
    palette: &Palette,
) -> Option<Rect> {
    if (mode == ClientShellMode::Terminal && endpoint_error.is_none()) || pane_area.is_empty() {
        return None;
    }

    let bar = Rect::new(
        pane_area.x,
        pane_area.y + pane_area.height.saturating_sub(1),
        pane_area.width,
        1,
    );
    let base = Style::default().fg(palette.overlay0).bg(palette.panel_bg);
    for x in bar.x..bar.x + bar.width {
        buffer[(x, bar.y)].set_symbol(" ").set_style(base);
    }

    let key = Style::default()
        .fg(palette.accent)
        .bg(palette.panel_bg)
        .add_modifier(Modifier::BOLD);
    let mode_style = Style::default()
        .fg(match palette.panel_bg {
            ratatui::style::Color::Reset => palette.surface_dim,
            color => color,
        })
        .bg(if mode == ClientShellMode::Resize {
            palette.mauve
        } else {
            palette.accent
        })
        .add_modifier(Modifier::BOLD);
    let prefix = keybinds.primary_prefix_label();
    let prefix_rhs = |bindings: &crate::config::ActionKeybinds| {
        bindings
            .prefix_rhs_label()
            .unwrap_or_else(|| tr("unset", "未设置").to_owned())
    };

    let mut segments = Vec::<(String, Style)>::new();
    if let Some(error) = endpoint_error {
        segments.extend([
            (tr(" ERROR ", " 错误 ").to_owned(), mode_style),
            (format!(" {error}"), base),
        ]);
    } else {
        match mode {
            ClientShellMode::Prefix => {
                segments.extend([
                    (tr(" PREFIX ", " 前缀键 ").to_owned(), mode_style),
                    (" ".to_owned(), base),
                    ("esc".to_owned(), key),
                    (tr(" cancel  ", " 取消  ").to_owned(), base),
                    (prefix, key),
                    (tr(" send prefix  ", " 发送前缀键  ").to_owned(), base),
                    (prefix_rhs(&keybinds.keybinds.workspace_picker), key),
                    (tr(" workspace nav  ", " 工作区导航  ").to_owned(), base),
                    (prefix_rhs(&keybinds.keybinds.help), key),
                    (tr(" keybinds", " 快捷键").to_owned(), base),
                ]);
            }
            ClientShellMode::Navigate => {
                segments.extend([
                    (tr(" NAVIGATE ", " 导航 ").to_owned(), mode_style),
                    (tr(" esc back  ", " esc 返回  ").to_owned(), base),
                    ("↑/↓".to_owned(), key),
                    (tr(" workspace  ", " 工作区  ").to_owned(), base),
                    ("tab".to_owned(), key),
                    (tr(" pane  ", " 窗格  ").to_owned(), base),
                    (prefix_rhs(&keybinds.keybinds.help), key),
                    (tr(" keybinds", " 快捷键").to_owned(), base),
                ]);
            }
            ClientShellMode::Resize => {
                segments.extend([
                    (tr(" RESIZE ", " 调整大小 ").to_owned(), mode_style),
                    ("  ".to_owned(), base),
                    ("h/l".to_owned(), key),
                    (tr(" width  ", " 宽度  ").to_owned(), base),
                    ("j/k".to_owned(), key),
                    (tr(" height  ", " 高度  ").to_owned(), base),
                    ("esc".to_owned(), key),
                    (tr(" done", " 完成").to_owned(), base),
                ]);
            }
            ClientShellMode::Copy => {
                let copy_mode = copy_mode?;
                if let Some(prompt) = copy_mode.search_prompt.as_ref() {
                    let marker = match prompt.direction {
                        crate::api::schema::PaneCopySearchDirection::Forward => "/",
                        crate::api::schema::PaneCopySearchDirection::Backward => "?",
                    };
                    buffer.set_stringn(
                        bar.x,
                        bar.y,
                        tr(" COPY ", " 复制 "),
                        usize::from(bar.width),
                        mode_style,
                    );
                    let prefix = 8.min(bar.width);
                    if bar.width >= 8 {
                        buffer.set_string(bar.x + 7, bar.y, marker, key);
                    }
                    let footer = tr("  enter search  esc cancel", "  enter 搜索  esc 取消");
                    let footer_width = if bar.width >= 50 {
                        display_width(footer)
                    } else {
                        0
                    };
                    let field = Rect::new(
                        bar.x + prefix,
                        bar.y,
                        bar.width.saturating_sub(prefix + footer_width),
                        1,
                    );
                    if let Some(cursor) = text_editor::render(
                        buffer,
                        field,
                        &prompt.query,
                        Style::default().fg(palette.text).bg(palette.panel_bg),
                    ) {
                        buffer[(cursor.x, cursor.y)]
                            .set_style(Style::default().fg(palette.panel_bg).bg(palette.text));
                    }
                    if footer_width > 0 {
                        buffer.set_string(bar.right() - footer_width, bar.y, footer, base);
                    }
                    return Some(bar);
                } else {
                    let select = if copy_mode.selection.is_some() {
                        tr("selecting", "选择中")
                    } else {
                        tr("select", "选择")
                    };
                    let match_status = copy_mode
                        .search_current_global
                        .map(|current| format!(" {}/{}", current + 1, copy_mode.search_total))
                        .or_else(|| (!copy_mode.search_query.is_empty()).then(|| " 0/0".to_owned()))
                        .unwrap_or_default();
                    let (exit_keys, exit_label) =
                        if copy_mode.search_query.is_empty() && copy_mode.selection.is_none() {
                            ("q/esc", tr(" exit", " 退出"))
                        } else {
                            ("esc", tr(" clear  q exit", " 清除  q 退出"))
                        };
                    segments.extend([
                        (tr(" COPY ", " 复制 ").to_owned(), mode_style),
                        (" ".to_owned(), base),
                        ("h/j/k/l w/b/e { }".to_owned(), key),
                        (tr(" move  ", " 移动  ").to_owned(), base),
                        ("/ ?".to_owned(), key),
                        (tr(" search  ", " 搜索  ").to_owned(), base),
                        ("n/N".to_owned(), key),
                        (
                            format!(" {}{match_status}  ", tr("repeat", "继续查找")),
                            base,
                        ),
                        ("v/space".to_owned(), key),
                        (format!(" {select}  "), base),
                        ("y/enter".to_owned(), key),
                        (tr(" copy  ", " 复制  ").to_owned(), base),
                        (exit_keys.to_owned(), key),
                        (exit_label.to_owned(), base),
                    ]);
                }
            }
            ClientShellMode::Terminal => unreachable!(),
        }
    }

    let mut x = bar.x;
    let end = bar.x + bar.width;
    for (text, style) in segments {
        if x >= end {
            break;
        }
        let remaining = end - x;
        buffer.set_stringn(x, bar.y, &text, usize::from(remaining), style);
        x = x.saturating_add(
            u16::try_from(UnicodeWidthStr::width(text.as_str()))
                .unwrap_or(u16::MAX)
                .min(remaining),
        );
    }
    if update_available && mode == ClientShellMode::Navigate {
        let width = 13.min(bar.width);
        let area = Rect::new(bar.right().saturating_sub(width), bar.y, width, 1);
        buffer.set_style(area, Style::default().bg(palette.panel_bg));
        put_right_text(
            buffer,
            area,
            area.y,
            tr(" update ready", " 更新已就绪"),
            Style::default()
                .fg(palette.accent)
                .bg(palette.panel_bg)
                .add_modifier(Modifier::BOLD),
        );
    }
    Some(bar)
}

pub(super) struct ShellRenderState<'a> {
    pub(super) machine_diagnostics: &'a super::machine_diagnostics::MachineDiagnostics,
    pub(super) endpoints: &'a [ClientShellEndpoint],
    pub(super) active_endpoint_id: &'a ClientEndpointId,
    pub(super) collapsed_endpoints: &'a HashSet<ClientEndpointId>,
    pub(super) collapsed_groups: &'a HashSet<String>,
    pub(super) remote_collapsed_groups: &'a HashMap<ClientEndpointId, HashSet<String>>,
    pub(super) workspace_scroll: &'a mut usize,
    pub(super) agent_scroll: &'a mut usize,
    pub(super) tab_scroll: &'a mut usize,
    pub(super) reveal_focused_workspace: &'a mut bool,
    pub(super) reveal_focused_tab: &'a mut bool,
    pub(super) sidebar_collapsed: bool,
    pub(super) sidebar_section_split: f32,
    pub(super) tab_drag_insert_index: Option<usize>,
    pub(super) selected_workspace_id: Option<&'a WorkspaceNavigationTarget>,
    pub(super) reveal_navigation_workspace: &'a mut bool,
    pub(super) dragged_workspace_id: Option<&'a str>,
    pub(super) workspace_drop_indicator_row: Option<u16>,
}

pub(super) fn render_shell(
    buffer: &mut Buffer,
    layout: ClientShellLayout,
    snapshot: &ClientShellSnapshot,
    config: &ClientShellConfig,
    mut state: ShellRenderState<'_>,
) -> ShellHitMap {
    let mut hits = ShellHitMap::default();
    let acp_tabs = state.active_endpoint_id.is_local() && super::actions::acp_native_tabs_mode();
    if layout.mobile_header.height > 0 {
        super::mobile::render_mobile_header(
            buffer,
            layout.mobile_header,
            snapshot,
            config,
            acp_tabs,
            &mut hits,
        );
    }
    if layout.sidebar.width > 0 {
        if state.endpoints.len() > 1 {
            if state.sidebar_collapsed {
                super::endpoint_sidebar::render_collapsed(
                    buffer,
                    layout.sidebar,
                    config,
                    &mut state,
                    &mut hits,
                );
            } else {
                super::endpoint_sidebar::render_expanded(
                    buffer,
                    layout.sidebar,
                    Some(snapshot),
                    config,
                    &mut state,
                    &mut hits,
                );
            }
        } else if state.sidebar_collapsed {
            render_collapsed_sidebar(
                buffer,
                layout.sidebar,
                snapshot,
                config,
                &mut state,
                &mut hits,
            );
        } else {
            render_sidebar(
                buffer,
                layout.sidebar,
                snapshot,
                config,
                &mut state,
                &mut hits,
            );
        }
    }
    if layout.tab_bar.height > 0 {
        render_tab_bar(
            buffer,
            layout.tab_bar,
            snapshot,
            config,
            state.tab_scroll,
            state.reveal_focused_tab,
            state.tab_drag_insert_index,
            acp_tabs,
            &mut hits,
        );
    }
    if !config.mouse_capture {
        hits.sidebar_divider = Rect::default();
        hits.sidebar_section_divider = Rect::default();
        hits.workspace_scrollbar = Rect::default();
        hits.agent_scrollbar = Rect::default();
        hits.agent_sort_toggle = Rect::default();
        hits.new_workspace = Rect::default();
        hits.open_workspace = Rect::default();
        hits.machines.clear();
        hits.workspaces.clear();
        hits.agents.clear();
        hits.endpoint_agents.clear();
        hits.tab_scroll_left = Rect::default();
        hits.tab_scroll_right = Rect::default();
        hits.new_tab = Rect::default();
        hits.pane_splits.clear();
    }
    hits
}

pub(super) fn put_right_text(buffer: &mut Buffer, area: Rect, y: u16, text: &str, style: Style) {
    let width = display_width(text).min(area.width);
    put_text(
        buffer,
        area.right().saturating_sub(width),
        y,
        width,
        text,
        style,
    );
}

pub(super) fn put_segment(
    buffer: &mut Buffer,
    x: u16,
    y: u16,
    right: u16,
    text: &str,
    style: Style,
) -> u16 {
    let width = display_width(text).min(right.saturating_sub(x));
    put_text(buffer, x, y, width, text, style);
    x.saturating_add(width)
}

pub(super) fn put_text(buffer: &mut Buffer, x: u16, y: u16, width: u16, text: &str, style: Style) {
    if width == 0 || y >= buffer.area.bottom() || x >= buffer.area.right() {
        return;
    }
    buffer.set_stringn(x, y, text, width as usize, style);
}

pub(super) fn display_width(text: &str) -> u16 {
    UnicodeWidthStr::width(text).min(u16::MAX as usize) as u16
}

#[cfg(test)]
#[test]
fn pane_gutters_clean_only_the_reserved_columns() {
    let palette = Palette::terminal_light();
    let area = Rect::new(0, 0, 90, 10);
    let layout = ClientShellLayout {
        sidebar: Rect::new(0, 0, 24, 10),
        tab_bar: Rect::new(24, 0, 42, 1),
        pane_surface: Rect::new(24, 1, 42, 9),
        mobile_header: Rect::default(),
    };
    let mut buffer = Buffer::empty(area);
    let old = Style::default()
        .bg(palette.red)
        .add_modifier(Modifier::REVERSED);
    buffer.set_style(area, old);
    buffer[(23, 4)].set_symbol("界").skip = true;
    buffer[(66, 4)].set_symbol("│");
    paint_pane_gutters(&mut buffer, &layout, &palette);
    for y in 0..10 {
        for x in [23, 66] {
            let cell = &buffer[(x, y)];
            assert_eq!(cell.symbol(), " ");
            assert_eq!(cell.bg, palette.panel_bg);
            assert!(!cell.skip);
            assert!(cell.modifier.is_empty());
        }
        for x in [22, 24, 65, 67] {
            assert_eq!(buffer[(x, y)].bg, palette.red);
        }
    }
}
