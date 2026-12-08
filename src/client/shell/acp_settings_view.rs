//! Native settings view for ACP registration and the separate CLI inventory.
use super::*;
#[cfg(test)]
use crate::client::shell::settings::integration_needs_install;
use crate::client::shell::settings::{
    acp_is_ready, cli_status, connection_actions_for_row, connection_rows,
};
use unicode_segmentation::UnicodeSegmentation;

type ActionHits = Vec<(Rect, AcpUiAction)>;

#[derive(Default)]
pub(super) struct AcpView {
    pub(super) choices: Vec<(Rect, usize)>,
    pub(super) actions: ActionHits,
    pub(super) cursor: Option<crate::protocol::CursorState>,
}

fn line(area: Rect, y: u16) -> Rect {
    if y >= area.bottom() {
        Rect::default()
    } else {
        Rect::new(area.x, y, area.width, 1)
    }
}

fn style(palette: &Palette, color: ratatui::style::Color) -> Style {
    Style::default().fg(color).bg(palette.panel_bg)
}

fn text(buffer: &mut Buffer, row: Rect, value: &str, style: Style) {
    if !row.is_empty() {
        put_text(buffer, row.x, row.y, row.width, value, style);
    }
}

fn control(
    buffer: &mut Buffer,
    rect: Rect,
    label: &str,
    action: AcpUiAction,
    active: bool,
    palette: &Palette,
    hits: &mut ActionHits,
) {
    if rect.is_empty() {
        return;
    }
    let style = if active {
        choice_style(true, palette)
    } else {
        Style::default()
            .fg(palette.text)
            .bg(palette.surface0)
            .add_modifier(Modifier::BOLD)
    };
    button(buffer, rect, label, style);
    hits.push((rect, action));
}

// Contextual shortcuts are ordinary footer text, not raised keycaps.
// Their existing layout rect remains the mouse hit target.
fn context_action(
    buffer: &mut Buffer,
    rect: Rect,
    label: &str,
    action: AcpUiAction,
    palette: &Palette,
    shortcut_fg: ratatui::style::Color,
    hits: &mut ActionHits,
) {
    if rect.is_empty() {
        return;
    }
    text(buffer, rect, label, style(palette, palette.text));
    let trimmed = label.trim_start();
    let indent = display_width(&label[..label.len() - trimmed.len()]);
    if let Some(key) = trimmed
        .split_whitespace()
        .next()
        .filter(|_| indent < rect.width)
    {
        let shortcut = Rect::new(
            rect.x + indent,
            rect.y,
            display_width(key).min(rect.width - indent),
            1,
        );
        text(
            buffer,
            shortcut,
            key,
            style(palette, shortcut_fg).add_modifier(Modifier::BOLD),
        );
    }
    hits.push((rect, action));
}

type Control = (&'static str, AcpUiAction, bool);

fn flow(area: Rect, controls: Vec<Control>) -> Vec<(Rect, Control)> {
    let mut result = Vec::with_capacity(controls.len());
    let (mut x, mut y) = (area.x, area.y);
    for item in controls {
        let width = display_width(item.0).min(area.width);
        if width == 0 {
            break;
        }
        if x.saturating_add(width) > area.right() {
            x = area.x;
            y = y.saturating_add(1);
        }
        if y >= area.bottom() {
            break;
        }
        result.push((Rect::new(x, y, width, 1), item));
        x = x.saturating_add(width + 1);
    }
    result
}

fn fits_footer(available: Rect, controls: &[Control]) -> bool {
    let width = controls
        .iter()
        .enumerate()
        .fold(0u16, |width, (index, item)| {
            width
                .saturating_add(display_width(item.0))
                .saturating_add(u16::from(index > 0))
        });
    available.height == 1 && width > 0 && width <= available.width
}

// At the standard popup width, reserve Esc first. Drop one padding cell
// per action if needed before falling back to a multi-row narrow layout.
fn compact_footer(available: Rect, controls: &[Control]) -> Option<Vec<Control>> {
    if fits_footer(available, controls) {
        return Some(controls.to_vec());
    }
    let reduced = controls
        .iter()
        .map(|&(label, action, active)| (label.trim_end(), action, active))
        .collect::<Vec<_>>();
    if fits_footer(available, &reduced) {
        return Some(reduced);
    }
    let tight = reduced
        .iter()
        .map(|&(label, action, active)| (label.trim_start(), action, active))
        .collect::<Vec<_>>();
    fits_footer(available, &tight).then_some(tight)
}

/// Pack actions from the right edge. The final row shares space with Esc;
/// additional rows use the full panel width and stay below the instructions.
fn bottom_controls(
    area: Rect,
    footer: Rect,
    controls: Vec<Control>,
    top: u16,
) -> Vec<(Rect, Control)> {
    let has_footer = footer.height == 1 && footer.y >= area.bottom();
    let mut y = if has_footer {
        footer.y
    } else {
        area.bottom().saturating_sub(1)
    };
    let mut x = if has_footer {
        footer.right()
    } else {
        area.right()
    };
    let fitted = if has_footer {
        compact_footer(footer, &controls)
    } else {
        None
    };
    let on_one_row = fitted.is_some();
    let controls = fitted.unwrap_or(controls);
    let mut result = Vec::with_capacity(controls.len());
    for mut item in controls.into_iter().rev() {
        if !on_one_row {
            item.0 = item.0.trim();
        }
        let width = display_width(item.0).min(area.width);
        if width == 0 {
            continue;
        }
        if x.saturating_sub(area.x) < width {
            if y <= top {
                break;
            }
            y = y.saturating_sub(1);
            x = area.right();
        }
        if y < top {
            break;
        }
        let start = x.saturating_sub(width);
        result.push((Rect::new(start, y, width, 1), item));
        x = start.saturating_sub(1).max(area.x);
    }
    result.reverse();
    result
}

fn actions(
    buffer: &mut Buffer,
    controls: Vec<(Rect, Control)>,
    palette: &Palette,
    hits: &mut ActionHits,
) {
    for (rect, (label, action, active)) in controls {
        control(buffer, rect, label, action, active, palette, hits);
    }
}

fn status_acp(
    provider: &NativeAcpProvider,
    compact: bool,
    palette: &Palette,
) -> (&'static str, ratatui::style::Color) {
    if !acp_is_ready(provider) {
        return (tr("Not connected", "未接入"), palette.overlay1);
    }
    let source = match provider.acp_source.as_str() {
        "" => match provider.acp_kind.as_str() {
            "native-recipe" => "native",
            "separate-adapter" => "adapter",
            "saved" => "saved",
            _ => "none",
        },
        source => source,
    };
    let label = match (source, compact) {
        ("native", false) => tr("Native ACP", "原生 ACP"),
        ("native", true) => tr("Native", "原生"),
        ("adapter", _) => tr("Adapter", "适配器"),
        ("manual", false) => tr("Manual adapter", "手动适配器"),
        ("manual", true) => tr("Manual", "手动"),
        ("saved", false) => tr("Configured ACP", "已配置 ACP"),
        ("saved", true) => tr("Set", "已配置"),
        (_, false) => tr("Connected", "已接入"),
        (_, true) => tr("Set", "已接入"),
    };
    (label, palette.accent)
}

fn status_login(state: &str, palette: &Palette) -> (&'static str, ratatui::style::Color) {
    match state {
        "logged-in" => (tr("Signed in", "已登录"), palette.green),
        "logged-out" => (tr("Not signed in", "未登录"), palette.yellow),
        "missing" => (tr("Not installed", "未安装"), palette.overlay1),
        "installed" => (tr("Installed", "已安装"), palette.overlay1),
        "unknown" => (tr("Unconfirmed", "待确认"), palette.overlay1),
        _ => ("", palette.overlay1),
    }
}

// A visual line may contain double-width Chinese graphemes, an unbroken Windows path,
// a URL, or a language-neutral machine error.
fn wrap_lines(value: &str, width: u16, limit: u16) -> Vec<String> {
    let mut lines = Vec::new();
    if width == 0 || limit == 0 {
        return lines;
    }
    let mut row = String::new();
    let mut used = 0u16;
    for grapheme in value.graphemes(true) {
        let cells = display_width(grapheme);
        if grapheme.chars().any(|c| c == '\n' || c == '\r') || used + cells > width {
            lines.push(std::mem::take(&mut row));
            used = 0;
            if lines.len() >= usize::from(limit) {
                return lines;
            }
            if grapheme.chars().any(|c| c == '\n' || c == '\r') {
                continue;
            }
        }
        row.push_str(grapheme);
        used += cells;
    }
    if !row.is_empty() {
        lines.push(row);
    }
    lines
}

fn cli_display_name(name: &str) -> &str {
    let name = name.trim_end();
    if let Some((base, suffix)) = name.rsplit_once(' ') {
        if suffix.eq_ignore_ascii_case("CLI") && !base.trim_end().is_empty() {
            return base.trim_end();
        }
    }
    name
}

fn draw_wrapped(buffer: &mut Buffer, area: Rect, value: &str, style: Style) {
    for (offset, value) in wrap_lines(value, area.width, area.height)
        .iter()
        .enumerate()
    {
        text(buffer, line(area, area.y + offset as u16), value, style);
    }
}

pub(super) fn render_pages(
    buffer: &mut Buffer,
    area: Rect,
    settings: &ClientSettingsOverlay,
    palette: &Palette,
    hits: &mut ActionHits,
) -> u16 {
    let page = settings.acp_manage.page;
    let pages = flow(
        area,
        vec![
            (" 1 ACP ", AcpUiAction::AcpPage, page == AcpPage::Acp),
            (" 2 CLI ", AcpUiAction::CliPage, page == AcpPage::Cli),
        ],
    );
    let height = pages.last().map_or(0, |(rect, _)| rect.y - area.y + 1);
    if !settings.acp_manage.blocking() {
        actions(buffer, pages, palette, hits);
    } else {
        for (rect, (label, _, active)) in pages {
            let color = if active {
                palette.accent
            } else {
                palette.overlay1
            };
            text(buffer, rect, label, style(palette, color));
        }
    }
    height
}

pub(super) fn render(
    buffer: &mut Buffer,
    area: Rect,
    settings: &ClientSettingsOverlay,
    palette: &Palette,
    footer: Rect,
) -> AcpView {
    let mut view = AcpView::default();
    if area.is_empty() {
        return view;
    }
    let manage = &settings.acp_manage;
    if let Some(edit) = &manage.edit {
        render_edit(buffer, area, settings, edit, palette, &mut view);
        return view;
    }
    if manage.confirm.is_some() {
        let height = render_pages(buffer, area, settings, palette, &mut view.actions);
        let body = Rect::new(
            area.x,
            area.y + height,
            area.width,
            area.height.saturating_sub(height),
        );
        render_confirm(buffer, body, settings, palette, footer, &mut view);
        return view;
    }

    let acp_page = matches!(manage.page, AcpPage::Acp);
    let busy = manage.busy.is_some();
    let page_height = render_pages(buffer, area, settings, palette, &mut view.actions);
    let rows = connection_rows(settings);
    let selected = rows.get(settings.selected);
    let selected_provider = selected.map(|row| row.provider.as_ref());

    let details = area.height >= 10;
    let mini = area.height < 5;
    let mut y = area.y.saturating_add(page_height);
    if !mini {
        let lead = settings
            .acp
            .adapter
            .as_deref()
            .map(|id| {
                settings
                    .acp
                    .providers
                    .iter()
                    .find(|item| item.id == id)
                    .map_or(id, |item| item.name.as_str())
            })
            .unwrap_or(tr("None", "未设置"));
        let overview = if acp_page {
            format!("{} {lead}", tr("Main agent:", "主智能体："))
        } else {
            tr("CLI sign-in status", "CLI 登录状态").to_owned()
        };
        text(
            buffer,
            line(area, y),
            &overview,
            style(palette, palette.overlay1),
        );
        y = y.saturating_add(1);
    }

    let controls = if !busy && !mini {
        selected_provider.map_or_else(Vec::new, |provider| {
            connection_actions_for_row(settings, provider)
                .into_iter()
                .filter_map(|action| {
                    Some((
                        match action {
                            AcpUiAction::Docs => tr(" U Instructions ", " U 使用说明 "),
                            AcpUiAction::SetLead => tr(" Enter Set main ", " Enter 设为主智能体 "),
                            AcpUiAction::Assist if provider.can_create => {
                                tr(" G Connect ", " G 接入 ")
                            }
                            AcpUiAction::Assist
                                if settings
                                    .acp
                                    .adapter
                                    .as_ref()
                                    .is_some_and(|id| settings.acp.adapters.contains(id)) =>
                            {
                                tr(" G Ask main agent ", " G 请主智能体协助 ")
                            }
                            AcpUiAction::Assist => tr(" G Add manually ", " G 手动接入 "),
                            AcpUiAction::Logout => tr(" O Sign out ", " O 退出登录 "),
                            AcpUiAction::Login => tr(" S Sign in ", " S 登录 "),
                            AcpUiAction::Download
                                if provider.download_mode.as_deref() == Some("npm") =>
                            {
                                tr(" D Install ", " D 安装 ")
                            }
                            AcpUiAction::Download => tr(" D Official site ", " D 官网 "),
                            _ => return None,
                        },
                        action,
                        false,
                    ))
                })
                .collect::<Vec<_>>()
        })
    } else {
        Vec::new()
    };
    let planned = bottom_controls(area, footer, controls, y.saturating_add(1));
    let footer_present = footer.height == 1 && footer.y >= area.bottom();
    let first_action_y = planned.first().map_or(footer.y, |(rect, _)| rect.y);
    let hint_y = if footer_present {
        let hint = first_action_y.saturating_sub(1);
        (hint >= y).then_some(hint)
    } else {
        None
    };
    let body_bottom = if let Some(hint) = hint_y {
        area.bottom().min(hint)
    } else {
        area.bottom()
            .min(planned.first().map_or(area.bottom(), |(rect, _)| rect.y))
    };

    let login_waiting = !acp_page
        && manage.busy.as_ref().is_some_and(|pending| {
            pending.action == AcpUiAction::Login
                && pending.login_provider.as_deref()
                    == selected_provider.map(|provider| provider.id.as_str())
        });
    let login_notice = if acp_page {
        None
    } else if login_waiting {
        Some(tr("Please wait", "请稍候"))
    } else {
        manage.login_notice.as_ref().and_then(|(id, message)| {
            (selected_provider.map(|provider| &provider.id) == Some(id)).then_some(message.as_str())
        })
    };
    let mut details_lines = Vec::new();
    if details {
        if let Some(provider) = selected_provider {
            if let Some(notice) = login_notice {
                details_lines.push((notice.into(), palette.accent));
            }
            if let Some(check) = provider.model_check.as_ref().filter(|_| !acp_page) {
                let summary = match (check.outcome.as_str(), check.stage.as_str()) {
                    ("passed", _) => tr("replied", "已回复"),
                    ("queued", "queue-reported") => tr("model reported a queue", "测试时模型排队"),
                    ("timeout", "process-started") => {
                        tr("no session event before timeout", "超时前未收到会话初始化")
                    }
                    ("timeout" | "model-timeout", _) => tr("timed out", "响应超时"),
                    ("unauthenticated", _) => tr("CLI requested sign-in", "CLI 要求登录"),
                    ("network", _) => tr("network error", "网络错误"),
                    ("region", _) => tr("region restricted", "地区受限制"),
                    ("quota", _) => tr("quota unavailable", "账户额度不足"),
                    ("unsupported", _) => tr("unsupported", "不支持测试"),
                    _ => tr("no verified reply", "未收到有效回复"),
                };
                details_lines.push((
                    format!(
                        "{} {} ({:.1}s)",
                        tr("Last model check:", "上次模型响应："),
                        summary,
                        f32::from(check.elapsed_ms.min(10000)) / 1000.0
                    ),
                    palette.overlay1,
                ));
            }
            if let Some(path) = &provider.cli_path {
                details_lines.push((
                    format!("{} {path}", tr("CLI path:", "CLI 路径：")),
                    palette.overlay1,
                ));
            }
        }
    }
    let message = if login_notice.is_some() {
        if details {
            None
        } else {
            login_notice
        }
    } else if busy {
        Some(tr("Working", "处理中"))
    } else if !acp_page && settings.installing_integrations {
        Some(tr("Installing Herdr hooks", "正在安装 Herdr 集成"))
    } else if !acp_page && settings.loading_integrations {
        Some(tr("Refreshing Herdr hooks", "正在刷新 Herdr 集成"))
    } else {
        settings.acp_message.as_deref().or_else(|| {
            if acp_page {
                None
            } else {
                settings.integration_messages.last().map(String::as_str)
            }
        })
    };
    let message_rows = if mini {
        0
    } else {
        body_bottom.saturating_sub(y + 2).min(2)
    };
    let message_lines = wrap_lines(message.unwrap_or(""), area.width, message_rows);
    let message_height = message_lines.len() as u16;
    let detail_budget = body_bottom
        .saturating_sub(y.saturating_add(message_height + 2))
        .min(4);
    let mut wrapped_details = Vec::new();
    for (value, color) in details_lines {
        let remaining = detail_budget.saturating_sub(wrapped_details.len() as u16);
        wrapped_details.extend(
            wrap_lines(&value, area.width, remaining)
                .into_iter()
                .map(|s| (s, color)),
        );
    }
    let reserved = message_height + wrapped_details.len() as u16;
    let list_height = body_bottom.saturating_sub(y).saturating_sub(reserved);
    let available = usize::from(list_height);
    let scroll = settings
        .selected
        .saturating_sub(available.saturating_sub(1));
    let list_end = y.saturating_add(list_height);
    if rows.is_empty() && list_height > 0 {
        text(
            buffer,
            line(area, y),
            if acp_page {
                tr(" No detected local CLI.", " 未检测到本机 CLI。")
            } else {
                tr(" No CLI entries.", " 没有 CLI 条目。")
            },
            style(palette, palette.overlay1),
        );
    }
    let compact = area.width < 36;
    let standard_login_width = ["logged-in", "logged-out", "missing", "installed", "unknown"]
        .iter()
        .map(|state| display_width(status_login(state, palette).0))
        .max()
        .unwrap_or(0);
    for (offset, (index, entry)) in rows
        .iter()
        .enumerate()
        .skip(scroll)
        .take(available)
        .enumerate()
    {
        let provider = entry.provider.as_ref();
        let row = line(area, y + offset as u16);
        let selected = index == settings.selected;
        let lead = settings.acp.adapter.as_deref() == Some(provider.id.as_str());
        let (status, color) = if acp_page {
            status_acp(provider, compact, palette)
        } else {
            ("", palette.overlay1)
        };
        let badge = if lead && acp_page && !compact {
            format!("{} | {status} ", tr("Main", "主"))
        } else {
            format!("{status} ")
        };
        let sty = choice_style(selected, palette);
        buffer.set_style(row, sty);
        let login_state = match (
            acp_page,
            cli_status(provider).0,
            provider.login_state.as_str(),
        ) {
            (true, "missing", _) => "",
            (true, "installed", "logged-out") => "logged-out",
            (true, "installed", _) => "unknown",
            (_, state, _) => state,
        };
        let (mut login, login_color) = status_login(login_state, palette);
        if compact && !crate::i18n::is_zh() {
            login = match login_state {
                "logged-in" => "In",
                "logged-out" => "Out",
                "missing" => "Absent",
                "installed" => "Local",
                "unknown" => "Check",
                _ => "",
            };
        }
        let login_width = if compact {
            display_width(login)
        } else {
            standard_login_width
        }
        .min(row.width.saturating_sub(5));
        let column_budget = row.width.saturating_sub(login_width + 5);
        let badge_width = if acp_page {
            display_width(&badge).min(column_budget)
        } else {
            0
        };
        let label_width = row.width.saturating_sub(login_width + badge_width);
        let label_area = Rect::new(row.x, row.y, label_width, 1);
        let badge_area = Rect::new(label_area.right(), row.y, badge_width, 1);
        let login_area = Rect::new(badge_area.right(), row.y, login_width, 1);
        let marker = if compact && lead && acp_page {
            "*"
        } else if selected {
            "▸"
        } else {
            " "
        };
        text(
            buffer,
            label_area,
            &format!(
                " {marker} {}",
                if acp_page {
                    &provider.name
                } else {
                    cli_display_name(&provider.name)
                }
            ),
            sty,
        );
        text(
            buffer,
            badge_area,
            &badge,
            if selected { sty } else { style(palette, color) },
        );
        text(
            buffer,
            login_area,
            login,
            if selected {
                sty
            } else {
                style(palette, login_color)
            },
        );
        if !busy {
            view.choices.push((row, index));
        }
    }

    y = list_end;
    for (value, color) in wrapped_details {
        text(buffer, line(area, y), &value, style(palette, color));
        y += 1;
    }
    for message in message_lines {
        text(
            buffer,
            line(area, y),
            &message,
            style(palette, palette.accent),
        );
        y += 1;
    }
    if let Some(hint_y) = hint_y.filter(|_| !busy) {
        text(
            buffer,
            Rect::new(area.x, hint_y, area.width, 1),
            tr(
                " Up/Down Select | 1/2 Connection pages | Tab Settings section",
                " Up/Down 选择 | 1/2 切换连接分页 | Tab 切换设置选项卡",
            ),
            style(palette, palette.overlay1),
        );
    }
    for (rect, (label, action, _)) in planned {
        context_action(
            buffer,
            rect,
            label,
            action,
            palette,
            palette.accent,
            &mut view.actions,
        );
    }
    view
}

fn render_edit(
    buffer: &mut Buffer,
    area: Rect,
    settings: &ClientSettingsOverlay,
    edit: &AcpEdit,
    palette: &Palette,
    view: &mut AcpView,
) {
    let title = if edit.assisted {
        tr(
            " Review the agent's ACP proposal",
            " 检查智能体建议的 ACP 配置",
        )
    } else {
        tr(" Add manually", " 手动添加")
    };
    let normal = style(palette, palette.text);
    let muted = style(palette, palette.overlay1);
    let busy = settings.acp_manage.busy.is_some();
    text(
        buffer,
        line(area, area.y),
        title,
        normal.add_modifier(Modifier::BOLD),
    );
    let labels = [
        tr("ID", "标识"),
        tr("Executable", "可执行文件"),
        tr("Args (JSON)", "参数 (JSON)"),
    ];
    let separation = u16::from(area.height >= 10);
    let inputs_y = area.y + 1 + separation;
    let label_width = labels.iter().map(|s| display_width(s)).max().unwrap_or(0) + 2;
    for (index, (label, editor)) in labels.into_iter().zip(edit.fields.iter()).enumerate() {
        let y = inputs_y + index as u16 * (1 + separation);
        let row = line(area, y);
        if row.is_empty() {
            break;
        }
        let focus = edit.field == index && !busy;
        let label_area = Rect::new(row.x, row.y, label_width.min(row.width / 2), 1);
        text(
            buffer,
            label_area,
            label,
            if focus { normal } else { muted },
        );
        let field = Rect::new(
            label_area.right(),
            y,
            row.right().saturating_sub(label_area.right()),
            1,
        );
        let field_style = normal.bg(if focus {
            palette.surface1
        } else {
            palette.surface0
        });
        let cursor = text_editor::render(buffer, field, editor, field_style);
        if !busy {
            if focus {
                view.cursor = cursor;
            }
            view.actions.push((row, AcpUiAction::EditField(index)));
        }
    }
    let mut y = inputs_y + 3 * (1 + separation);
    if area.height >= 13 {
        text(
            buffer,
            line(area, y),
            tr(
                " Use a full executable path and a JSON list of arguments, e.g. [\"acp\"] or [].",
                " 请填写可执行文件的完整路径，参数用 JSON 数组，例如 [\"acp\"] 或 []。",
            ),
            muted,
        );
        y += 1;
    }
    if let Some(message) = settings
        .acp_message
        .as_deref()
        .or_else(|| busy.then(|| tr("Working", "处理中")))
    {
        text(
            buffer,
            line(area, y),
            message,
            style(palette, palette.accent),
        );
        y += 1;
    }
    if !busy {
        let inputs = Rect::new(area.x, y, area.width, area.bottom().saturating_sub(y));
        actions(
            buffer,
            flow(
                inputs,
                vec![
                    (
                        tr(" Enter Save ", " Enter 保存 "),
                        AcpUiAction::Submit,
                        true,
                    ),
                    (
                        tr(" Esc Cancel ", " Esc 取消 "),
                        AcpUiAction::CancelEdit,
                        false,
                    ),
                ],
            ),
            palette,
            &mut view.actions,
        );
    }
}

fn render_confirm(
    buffer: &mut Buffer,
    area: Rect,
    settings: &ClientSettingsOverlay,
    palette: &Palette,
    footer: Rect,
    view: &mut AcpView,
) {
    let busy = settings.acp_manage.busy.is_some();
    let proposal = settings.acp_manage.proposal.as_ref();
    let rows = connection_rows(settings);
    let provider = rows.get(settings.selected).map(|row| row.provider.as_ref());
    let name = provider.map_or("", |p| p.name.as_str());
    let target = proposal.map_or(name, |p| {
        provider
            .filter(|row| row.id == p.id)
            .map_or(p.id.as_str(), |row| row.name.as_str())
    });
    let download = provider.and_then(|p| p.download.as_deref()).unwrap_or("");
    let npm = provider
        .is_some_and(|p| p.cli_state == "missing" && p.download_mode.as_deref() == Some("npm"));
    let (label, body, accept) = match settings.acp_manage.confirm {
        Some(AcpUiAction::Logout) => (
            tr("Confirm sign-out", "确认退出登录"),
            format!(
                "{} {target}？",
                tr("Sign out of the local CLI", "退出此本机 CLI 的账号")
            ),
            tr(" Enter Sign out ", " Enter 确认退出 "),
        ),
        Some(AcpUiAction::Assist) if proposal.is_some_and(|p| p.action == "manual-guide") => {
            let guide = proposal.unwrap();
            (
                tr(" Review the manual ACP guide", " 审阅手动接入方案"),
                format!(
                    "{}\n{}\n{}",
                    tr(
                        "Nothing was installed or configured.",
                        "尚未安装或修改配置。"
                    ),
                    guide.args.first().map_or("", String::as_str),
                    guide.args.get(1).map_or("", String::as_str)
                ),
                tr(" Enter Done ", " Enter 完成 "),
            )
        }
        Some(AcpUiAction::Assist) => {
            let display_name = |id: &str| {
                settings
                    .acp
                    .providers
                    .iter()
                    .find(|p| p.id == id)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| id.to_owned())
            };
            let subject = proposal.map_or_else(|| name.to_owned(), |p| display_name(&p.id));
            let built_in = proposal.is_some_and(|p| p.args.is_empty());
            let lead = proposal.and_then(|p| p.args.first()).map_or_else(
                || tr("built-in recipe", "内置方案").to_owned(),
                |id| display_name(id),
            );
            (
                if built_in {
                    tr(
                        " Review the built-in ACP setup?",
                        " 查看内置 ACP 接入方案？",
                    )
                } else {
                    tr(" Ask the main agent for help?", " 请求主智能体协助？")
                },
                format!(
                    "{} {subject}  |  {} {lead}\n{}",
                    tr("Target:", "目标："),
                    if built_in {
                        tr("Source:", "来源：")
                    } else {
                        tr("Main agent:", "主智能体：")
                    },
                    if built_in {
                        tr(
                            "Review only. No package is installed or configured yet.",
                            "仅审阅方案；这一步不安装或更改配置。",
                        )
                    } else {
                        tr(
                            "Read-only official lookup and ACP proposal only. No changes or installation.",
                            "只查询官方资料并给出方案；这一步不安装或更改配置。",
                        )
                    },
                ),
                tr(" Enter Request ", " Enter 请求 "),
            )
        }
        Some(AcpUiAction::Download) if npm => (
            tr(
                " Install the provider’s CLI package?",
                " 安装该智能体的 CLI 软件包？",
            ),
            format!("{name} | {download}"),
            tr(" Enter Install ", " Enter 安装 "),
        ),
        Some(AcpUiAction::Download) => (
            tr(
                " Open the provider’s official download page?",
                " 打开该智能体的官方下载页？",
            ),
            format!("{name} | {download}"),
            tr(" Enter Open ", " Enter 打开 "),
        ),
        Some(AcpUiAction::SetLead) if proposal.is_some_and(|p| p.action == "create-lead") => {
            let planned = proposal.expect("checked create-lead proposal");
            (
                tr(
                    " Connect ACP and set it as the main agent?",
                    " 接入 ACP 并设为主智能体？",
                ),
                format!(
                    "{target}\n{} {}",
                    planned.command,
                    serde_json::to_string(&planned.args).unwrap_or_default()
                ),
                tr(" Enter Confirm ", " Enter 确认 "),
            )
        }
        Some(AcpUiAction::Create) => (
            if provider.is_some_and(|row| row.acp_source == "native") {
                tr(" Connect native ACP?", " 接入原生 ACP？")
            } else {
                tr(
                    " Connect using this local ACP adapter?",
                    " 使用此本机适配器接入 ACP？",
                )
            },
            format!(
                "{target} | {}{}",
                tr(
                    "Herdr will validate this entry before saving it. Nothing is downloaded.",
                    "Herdr 会先验证入口，再保存配置，不下载软件。"
                ),
                proposal
                    .filter(|p| !p.command.is_empty())
                    .map_or_else(String::new, |p| format!(
                        "\n{} {}",
                        p.command,
                        serde_json::to_string(&p.args).unwrap_or_default()
                    ))
            ),
            tr(" Enter Connect ", " Enter 确认接入 "),
        ),
        Some(AcpUiAction::InstallWrapper) => (
            tr(" Install the ACP adapter?", " 安装 ACP 适配器？"),
            format!(
                "{target} | {}",
                tr(
                    "This installs an additional package for ACP support.",
                    "此操作将安装 ACP 所需的额外软件包。"
                )
            ),
            tr(" Enter Install ", " Enter 安装 "),
        ),
        _ => return,
    };
    let title_rows = wrap_lines(label, area.width, 2).len() as u16;
    draw_wrapped(
        buffer,
        Rect::new(area.x, area.y, area.width, area.height.min(title_rows)),
        label,
        style(palette, palette.text),
    );
    let url_y = area.y + title_rows;
    let expanded = settings.acp_manage.confirm == Some(AcpUiAction::Assist)
        || matches!(
            settings.acp_manage.confirm,
            Some(AcpUiAction::Create | AcpUiAction::SetLead)
        ) && proposal.is_some();
    let url_rows = area
        .bottom()
        .saturating_sub(url_y + 2)
        .min(if expanded { 6 } else { 3 });
    draw_wrapped(
        buffer,
        Rect::new(area.x, url_y, area.width, url_rows),
        &body,
        style(palette, palette.overlay1),
    );
    let extra_pick = cfg!(windows)
        && !settings.acp_manage.remote_hooks
        && matches!(
            settings.acp_manage.confirm,
            Some(AcpUiAction::Create | AcpUiAction::InstallWrapper)
        )
        && proposal
            .is_some_and(|entry| matches!(entry.id.as_str(), "codex-acp" | "claude-acp" | "pi"));
    if extra_pick {
        let note = if busy {
            Some(tr("Checking selected location...", "正在查询所选位置……"))
        } else {
            settings.acp_message.as_deref()
        };
        if let Some(note) = note {
            draw_wrapped(
                buffer,
                Rect::new(
                    area.x,
                    url_y + url_rows,
                    area.width,
                    area.bottom().saturating_sub(url_y + url_rows).min(2),
                ),
                note,
                style(palette, palette.accent),
            );
        }
    }
    if busy || footer.is_empty() {
        return;
    }
    let cancel = tr(" Esc Cancel ", " Esc 取消 ");
    let cancel_width = display_width(cancel).min(footer.width);
    let cancel_rect = Rect::new(footer.right() - cancel_width, footer.y, cancel_width, 1);
    let mut controls = Vec::new();
    if extra_pick {
        controls.push((
            tr(" F Scan folder ", " F 扫描目录 "),
            AcpUiAction::PickAdapterDirectory,
            false,
        ));
    }
    controls.push((accept, AcpUiAction::Accept, false));
    let planned = bottom_controls(
        area,
        Rect::new(
            footer.x,
            footer.y,
            footer.width.saturating_sub(cancel_width + 1),
            1,
        ),
        controls,
        url_y + url_rows,
    );
    for (rect, (label, action, _)) in planned {
        context_action(
            buffer,
            rect,
            label,
            action,
            palette,
            palette.accent,
            &mut view.actions,
        );
    }
    context_action(
        buffer,
        cancel_rect,
        cancel,
        AcpUiAction::CancelEdit,
        palette,
        palette.accent,
        &mut view.actions,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inventory() -> ClientSettingsOverlay {
        ClientSettingsOverlay {
            section: ClientSettingsSection::Connections,
            selected: 0,
            appearance_editor: Default::default(),
            communication: Default::default(),
            appearance: Default::default(),
            original_theme_name: String::new(),
            original_palette: Palette::terminal_dark(),
            theme_preview: None,
            integrations: Vec::new(),
            integration_messages: Vec::new(),
            loading_integrations: false,
            installing_integrations: false,
            acp: NativeAcpSettings {
                adapter: Some("doubao".into()),
                providers: vec![
                    NativeAcpProvider {
                        id: "installed-no-acp".into(),
                        name: "Installed No ACP".into(),
                        cli_state: "installed".into(),
                        acp_state: "none".into(),
                        can_create: true,
                        ..Default::default()
                    },
                    NativeAcpProvider {
                        id: "doubao".into(),
                        name: "Boubao".into(),
                        cli_state: "installed".into(),
                        acp_state: "configured".into(),
                        acp_kind: "saved".into(),
                        acp_source: "native".into(),
                        login_state: "logged-in".into(),
                        ..Default::default()
                    },
                    NativeAcpProvider {
                        id: "missing-cli".into(),
                        name: "Missing Local CLI".into(),
                        cli_state: "missing".into(),
                        acp_state: "none".into(),
                        login_state: "logged-out".into(),
                        download: Some("https://example.invalid/download".into()),
                        download_mode: Some("guide".into()),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            acp_message: None,
            language_save: None,
            acp_manage: AcpManage::default(),
        }
    }

    fn rendered_row(buffer: &Buffer, y: u16) -> String {
        (buffer.area.x..buffer.area.right())
            .map(|x| buffer[(x, y)].symbol())
            .collect()
    }

    #[cfg(windows)]
    #[test]
    fn adapter_install_review_offers_reuse_before_the_install_action() {
        let mut settings = inventory();
        settings.acp_manage.confirm = Some(AcpUiAction::InstallWrapper);
        settings.acp_manage.proposal = Some(NativeAcpProposal {
            id: "claude-acp".into(),
            action: "install-wrapper".into(),
            command: String::new(),
            args: vec![],
            selection: None,
        });
        let area = Rect::new(0, 0, 80, 20);
        let mut buffer = Buffer::empty(Rect::new(0, 0, 80, 21));
        let view = render(
            &mut buffer,
            area,
            &settings,
            &Palette::terminal_dark(),
            Rect::new(0, 20, 80, 1),
        );
        let hits = view
            .actions
            .iter()
            .map(|(_, action)| *action)
            .collect::<Vec<_>>();
        assert!(hits.contains(&AcpUiAction::PickAdapterDirectory));
        assert!(hits.contains(&AcpUiAction::Accept));
        assert!(hits.contains(&AcpUiAction::CancelEdit));
    }

    #[test]
    fn login_has_one_inline_notice_for_the_selected_cli() {
        let area = Rect::new(0, 0, 92, 17);
        let mut settings = inventory();
        settings.acp_manage.page = AcpPage::Cli;
        settings.selected = 1;
        settings.acp.providers[0].cli_path = Some("C:/fixture/qodercn.cmd".into());
        let probe = |settings: &ClientSettingsOverlay| {
            let mut buffer = Buffer::empty(Rect::new(0, 0, 92, 18));
            render(
                &mut buffer,
                area,
                settings,
                &Palette::terminal_dark(),
                Rect::new(0, 17, 78, 1),
            );
            (0..18)
                .map(|y| rendered_row(&buffer, y))
                .collect::<Vec<_>>()
        };
        assert!(probe(&settings)
            .iter()
            .any(|line| line.contains("qodercn.cmd")));
        let (_sender, result) = std::sync::mpsc::channel();
        settings.acp_manage.busy = Some(AcpPending {
            action: AcpUiAction::Login,
            login_provider: Some("installed-no-acp".into()),
            login_deadline: None,
            result,
        });
        let rows = probe(&settings);
        let waiting = rows
            .iter()
            .position(|line| line.contains("Please wait"))
            .unwrap_or_else(|| panic!("missing waiting notice in {rows:?}"));
        assert!(rows[waiting + 1].contains("qodercn.cmd"));
        assert_eq!(
            rows.iter()
                .filter(|line| line.contains("Please wait"))
                .count(),
            1
        );
        assert!(!rows
            .iter()
            .any(|line| line.contains("could not be verified")));
        settings.acp_manage.busy = None;
        for notice in ["Signed in successfully", "Opening"] {
            settings.acp_manage.login_notice = Some(("installed-no-acp".into(), notice.into()));
            let rows = probe(&settings);
            let line = rows
                .iter()
                .position(|line| line.contains(notice))
                .unwrap_or_else(|| panic!("missing {notice} in {rows:?}"));
            assert!(rows[line + 1].contains("qodercn.cmd"));
            assert_eq!(rows.iter().filter(|line| line.contains(notice)).count(), 1);
            assert!(!rows
                .iter()
                .any(|line| line.contains("could not be verified")));
        }
        settings.selected = 0;
        assert!(!probe(&settings).iter().any(|line| line.contains("Opening")));
    }

    #[test]
    fn inventory_shows_cli_only_and_main_acp_as_separate_states() {
        let area = Rect::new(0, 0, 76, 18);
        let mut settings = inventory();
        settings.selected = 1;
        let mut buffer = Buffer::empty(area);
        let palette = Palette::terminal_dark();
        let result = render(&mut buffer, area, &settings, &palette, Rect::default());
        assert_eq!(result.choices.len(), 2, "ACP hides undetected CLI rows");
        let first = rendered_row(&buffer, result.choices[1].0.y);
        assert!(first.contains("Not connected"));
        assert!(
            first.contains("Installed No ACP")
                && !first.contains("CLI: Installed")
                && !first.contains("Login unknown")
        );
        let main = rendered_row(&buffer, result.choices[0].0.y);
        assert!(main.contains("Boubao"));
        assert!(main.contains("Main | Native ACP"));
        assert!(main.contains("Signed in"));
        assert!(!main.contains("Verified"));
        assert!(result
            .actions
            .iter()
            .any(|(_, action)| *action == AcpUiAction::Assist));
        assert!(!result
            .actions
            .iter()
            .any(|(_, action)| *action == AcpUiAction::Download));

        settings.acp_manage.page = AcpPage::Cli;
        settings.selected = 2;
        let mut buffer = Buffer::empty(area);
        let result = render(&mut buffer, area, &settings, &palette, Rect::default());
        assert_eq!(result.choices.len(), 3);
        let missing = rendered_row(&buffer, result.choices[2].0.y);
        assert!(missing.contains("Missing Local") && !missing.contains("Missing Local CLI"));
        assert!(missing.contains("Not installed") && !missing.contains("Not signed in"));
        assert!(result
            .actions
            .iter()
            .any(|(_, action)| *action == AcpUiAction::Download));
        assert!(!result
            .actions
            .iter()
            .any(|(_, action)| *action == AcpUiAction::Create));
    }

    #[test]
    fn connections_show_exactly_the_selected_row_actions_and_esc() {
        use super::super::settings::connection_actions;
        use AcpUiAction::{Assist, Docs, Download, Login, Logout, SetLead};
        let area = Rect::new(0, 0, 95, 18);
        let palette = Palette::terminal_dark();
        let mut settings = inventory();
        settings.acp.providers.truncate(1);
        let provider = &mut settings.acp.providers[0];
        provider.doc = None; // Instructions also use the helper's official fallback.
        type Case = (
            AcpPage,
            &'static str,
            &'static str,
            bool,
            bool,
            &'static [AcpUiAction],
        );
        let cases: &[Case] = &[
            (
                AcpPage::Acp,
                "configured",
                "logged-in",
                false,
                true,
                &[Docs, SetLead],
            ),
            (AcpPage::Acp, "verified", "logged-in", true, true, &[Docs]),
            (AcpPage::Acp, "configured", "unknown", false, true, &[Docs]),
            (AcpPage::Acp, "verified", "logged-out", true, true, &[Docs]),
            (
                AcpPage::Acp,
                "detected",
                "logged-in",
                false,
                true,
                &[Docs, SetLead, Assist],
            ),
            (
                AcpPage::Acp,
                "broken",
                "logged-in",
                true,
                true,
                &[Docs, SetLead, Assist],
            ),
            (
                AcpPage::Acp,
                "none",
                "unknown",
                false,
                true,
                &[Docs, Assist],
            ),
            (
                AcpPage::Acp,
                "detected",
                "logged-out",
                false,
                true,
                &[Docs, Assist],
            ),
            (
                AcpPage::Cli,
                "configured",
                "logged-in",
                false,
                true,
                &[Docs, Logout],
            ),
            (
                AcpPage::Cli,
                "none",
                "logged-out",
                false,
                true,
                &[Docs, Login],
            ),
            (AcpPage::Cli, "none", "unknown", false, true, &[Docs, Login]),
            (
                AcpPage::Cli,
                "none",
                "logged-out",
                false,
                false,
                &[Docs, Download],
            ),
        ];
        for &(page, acp_state, login, lead, installed, expected) in cases {
            settings.acp_manage.page = page;
            let provider = &mut settings.acp.providers[0];
            provider.acp_state = acp_state.into();
            provider.login_state = login.into();
            provider.cli_state = if installed { "installed" } else { "missing" }.into();
            settings.acp.adapter = lead.then(|| provider.id.clone());
            assert_eq!(connection_actions(&settings), expected);
            let mut buffer = Buffer::empty(area);
            let rendered =
                super::super::render_settings_overlay(&mut buffer, &settings, false, &palette)
                    .expect("connections Settings");
            assert_eq!(
                rendered
                    .acp_actions
                    .iter()
                    .filter_map(|(_, action)| (!matches!(
                        *action,
                        AcpUiAction::AcpPage | AcpUiAction::CliPage
                    ))
                    .then_some(*action))
                    .collect::<Vec<_>>(),
                expected,
            );
            assert!(!rendered.cancel.is_empty(), "Esc close must stay available");
        }
    }

    #[test]
    fn cli_list_merges_hooks_deduplicates_and_keeps_install_types_separate() {
        use crate::api::schema::{IntegrationInfo, IntegrationState, IntegrationTarget};
        let area = Rect::new(0, 0, 74, 16);
        let mut settings = inventory();
        settings.acp_manage.page = AcpPage::Cli;
        settings.acp.providers[1].id = "codex-acp".into();
        settings.acp.providers[1].name = "Codex CLI".into();
        settings.integrations = vec![
            IntegrationInfo {
                target: IntegrationTarget::Codex,
                label: "codex".into(),
                command: "codex".into(),
                available: true,
                state: IntegrationState::Outdated,
            },
            IntegrationInfo {
                target: IntegrationTarget::Omp,
                label: "omp".into(),
                command: "omp".into(),
                available: true,
                state: IntegrationState::NotInstalled,
            },
        ];
        let rows = connection_rows(&settings);
        assert_eq!(
            rows.iter()
                .filter(|row| row.provider.name.eq_ignore_ascii_case("codex cli")
                    || row.provider.name == "codex")
                .count(),
            1
        );
        assert!(rows.iter().any(|row| row.provider.name == "omp"));
        assert_eq!(
            rows[0].integration.unwrap().target,
            IntegrationTarget::Codex
        );
        drop(rows);
        let palette = Palette::terminal_dark();
        let mut buffer = Buffer::empty(area);
        settings.selected = 0;
        let result = render(&mut buffer, area, &settings, &palette, Rect::default());
        assert!(result
            .actions
            .iter()
            .any(|(_, action)| *action == AcpUiAction::Logout));
        assert!((area.y..area.bottom()).all(|y| !rendered_row(&buffer, y).contains("Update hooks")));
        assert!(!result
            .actions
            .iter()
            .any(|(_, action)| *action == AcpUiAction::Download));
        assert!(!rendered_row(&buffer, result.choices[1].0.y).contains("Hooks need update"));

        settings.acp_manage.remote_hooks = true;
        let rows = connection_rows(&settings);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|row| row.provider.id.starts_with("hook:")));
    }

    #[test]
    fn migrated_grok_build_has_one_catalog_row_without_legacy_cursor_hooks() {
        use crate::api::schema::{IntegrationInfo, IntegrationState, IntegrationTarget};
        let mut settings = inventory();
        settings.acp_manage.page = AcpPage::Cli;
        settings.acp.providers.push(NativeAcpProvider {
            id: "grok".into(),
            name: "Grok Build".into(),
            cli_state: "missing".into(),
            download: Some("https://grok.com/product/build".into()),
            ..Default::default()
        });
        settings.integrations = vec![
            IntegrationInfo {
                target: IntegrationTarget::Cursor,
                label: "cursor".into(),
                command: "cursor-agent".into(),
                available: true,
                state: IntegrationState::Current,
            },
            IntegrationInfo {
                target: IntegrationTarget::Grok,
                label: "grok".into(),
                command: "grok".into(),
                available: false,
                state: IntegrationState::NotInstalled,
            },
        ];
        let rows = connection_rows(&settings);
        assert!(rows.iter().all(|r| r.provider.id != "hook:cursor-agent"));
        let matches = rows
            .iter()
            .filter(|r| r.provider.id == "grok")
            .collect::<Vec<_>>();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].provider.cli_state, "missing");
        assert_eq!(
            matches[0].integration.unwrap().target,
            IntegrationTarget::Grok
        );
    }

    #[test]
    fn cli_groups_are_independently_alphabetized() {
        let mut settings = inventory();
        settings.acp_manage.page = AcpPage::Cli;
        settings.acp.providers.extend([
            NativeAcpProvider {
                id: "alpha".into(),
                name: "Alpha absent".into(),
                cli_state: "missing".into(),
                ..Default::default()
            },
            NativeAcpProvider {
                id: "aaron".into(),
                name: "Aaron local".into(),
                cli_state: "installed".into(),
                login_state: "logged-out".into(),
                ..Default::default()
            },
            NativeAcpProvider {
                id: "zulu".into(),
                name: "Zulu local".into(),
                cli_state: "installed".into(),
                ..Default::default()
            },
        ]);
        let rows = connection_rows(&settings);
        assert_eq!(
            rows.iter()
                .map(|row| row.provider.id.as_str())
                .collect::<Vec<_>>(),
            [
                "doubao",
                "aaron",
                "installed-no-acp",
                "zulu",
                "alpha",
                "missing-cli"
            ]
        );
    }

    #[test]
    fn all_former_integration_targets_remain_in_the_cli_inventory() {
        use crate::api::schema::{IntegrationInfo, IntegrationState, IntegrationTarget};
        let mut settings = inventory();
        settings.acp_manage.page = AcpPage::Cli;
        settings.acp.providers[1].id = "codex-acp".into();
        settings.acp.providers[1].name = "Codex".into();

        settings.integrations = IntegrationTarget::ALL
            .into_iter()
            .rev()
            .map(|target| {
                let name = crate::integration::integration_target_label(target);
                IntegrationInfo {
                    target,
                    label: name.to_owned(),
                    command: name.to_owned(),
                    available: matches!(target, IntegrationTarget::Codex | IntegrationTarget::Omp),
                    state: IntegrationState::NotInstalled,
                }
            })
            .collect();

        let rows = connection_rows(&settings);
        assert_eq!(rows.len(), IntegrationTarget::ALL.len() + 2);
        for target in IntegrationTarget::ALL {
            assert_eq!(
                rows.iter()
                    .filter(|row| row.integration.is_some_and(|hook| hook.target == target))
                    .count(),
                1
            );
        }
        assert_eq!(
            rows.iter()
                .filter(|row| row.provider.name.eq_ignore_ascii_case("codex"))
                .count(),
            1
        );
        let ctrl = rows
            .iter()
            .find(|row| row.provider.id == "hook:cursor")
            .unwrap();
        assert_eq!(ctrl.provider.cli_state, "missing");
        assert!(!integration_needs_install(ctrl.integration.unwrap()));
        let keys = rows
            .iter()
            .map(|row| {
                (
                    super::super::settings::cli_status(&row.provider).1,
                    row.provider.name.to_ascii_lowercase(),
                )
            })
            .collect::<Vec<_>>();
        assert!(keys.windows(2).all(|pair| pair[0] <= pair[1]));
        assert_eq!(
            rows.iter()
                .filter(|row| row.provider.cli_state == "installed")
                .count(),
            3
        );
        drop(rows);

        settings.acp_manage.page = AcpPage::Acp;
        assert_eq!(
            connection_rows(&settings).len(),
            2,
            "restored CLI rows stay out of ACP management"
        );
    }

    #[test]
    fn acp_source_takes_priority_over_legacy_saved_status() {
        let palette = Palette::terminal_dark();
        let mut provider = NativeAcpProvider {
            acp_state: "configured".into(),
            acp_kind: "saved".into(),
            acp_source: "adapter".into(),
            ..Default::default()
        };
        assert_eq!(status_acp(&provider, false, &palette).0, "Adapter");
        provider.acp_source = "manual".into();
        assert_eq!(status_acp(&provider, true, &palette).0, "Manual");
        provider.acp_source.clear();
        assert_eq!(status_acp(&provider, false, &palette).0, "Configured ACP");
        provider.acp_source = "none".into();
        assert_eq!(status_acp(&provider, false, &palette).0, "Connected");
        provider.acp_state = "detected".into();
        provider.acp_source = "native".into();
        assert_eq!(status_acp(&provider, false, &palette).0, "Not connected");
    }

    #[test]
    fn localized_login_distinguishes_unknown_from_logged_out() {
        crate::i18n::set_language("zh-CN");
        let palette = Palette::terminal_dark();
        let logged_in = status_login("logged-in", &palette).0;
        let logged_out = status_login("logged-out", &palette).0;
        let unknown = status_login("unknown", &palette).0;
        crate::i18n::set_language("en");
        assert_eq!(
            (logged_in, logged_out, unknown),
            ("已登录", "未登录", "待确认")
        );
    }

    #[test]
    fn connect_and_set_lead_confirmation_exposes_the_actual_launch_plan() {
        let screen = Rect::new(0, 0, 76, 18);
        let area = Rect::new(0, 0, 76, 17);
        let mut settings = inventory();
        settings.acp_manage.confirm = Some(AcpUiAction::SetLead);
        settings.acp_manage.proposal = Some(NativeAcpProposal {
            id: "fixture".into(),
            action: "create-lead".into(),
            command: "trusted-adapter.exe".into(),
            args: vec!["--acp".into()],
            selection: None,
        });
        let mut buffer = Buffer::empty(screen);
        let view = render(
            &mut buffer,
            area,
            &settings,
            &Palette::terminal_dark(),
            Rect::new(0, 17, 76, 1),
        );
        let text = (area.y..area.bottom())
            .map(|y| rendered_row(&buffer, y))
            .collect::<String>();
        assert!(text.contains("Connect ACP and set it as the main agent"));
        assert!(text.contains(r#"trusted-adapter.exe ["--acp"]"#));
        assert_eq!(
            view.actions
                .iter()
                .filter_map(|(rect, action)| (rect.y == 17).then_some(*action))
                .collect::<Vec<_>>(),
            [AcpUiAction::Accept, AcpUiAction::CancelEdit]
        );
    }

    #[test]
    fn confirmation_has_only_two_footer_actions_and_keeps_page_tabs() {
        let screen = Rect::new(0, 0, 76, 18);
        let area = Rect::new(0, 0, 76, 17);
        let mut settings = inventory();
        settings.acp_manage.confirm = Some(AcpUiAction::Create);
        let mut buffer = Buffer::empty(screen);
        let result = render(
            &mut buffer,
            area,
            &settings,
            &Palette::terminal_dark(),
            Rect::new(0, 17, 76, 1),
        );
        assert!(result.choices.is_empty());
        assert_eq!(
            result
                .actions
                .iter()
                .filter(|(rect, _)| rect.y < 17)
                .map(|(_, action)| *action)
                .collect::<Vec<_>>(),
            [AcpUiAction::AcpPage, AcpUiAction::CliPage]
        );
        assert!((0..17).all(|y| !rendered_row(&buffer, y).contains("Esc Cancel")));
        assert_eq!(
            result
                .actions
                .iter()
                .filter_map(|(rect, action)| (rect.y == 17).then_some(*action))
                .collect::<Vec<_>>(),
            [AcpUiAction::Accept, AcpUiAction::CancelEdit]
        );
    }

    #[test]
    fn connection_page_labels_are_identical_in_chinese_and_english() {
        let area = Rect::new(0, 0, 60, 3);
        let settings = inventory();
        let palette = Palette::terminal_dark();
        let render_tabs = |lang| {
            crate::i18n::set_language(lang);
            let mut buffer = Buffer::empty(area);
            let mut hits = Vec::new();
            render_pages(&mut buffer, area, &settings, &palette, &mut hits);
            (
                rendered_row(&buffer, 0),
                hits.into_iter()
                    .map(|(_, action)| action)
                    .collect::<Vec<_>>(),
            )
        };
        let english = render_tabs("en");
        let chinese = render_tabs("zh-CN");
        assert_eq!(english, chinese);
        assert!(chinese.0.contains("1 ACP") && chinese.0.contains("2 CLI"));
        assert_eq!(chinese.1, vec![AcpUiAction::AcpPage, AcpUiAction::CliPage]);
        crate::i18n::set_language("en");
    }

    #[test]
    fn cli_names_drop_only_the_trailing_cli_word() {
        for (before, after) in [
            ("GitHub Copilot CLI", "GitHub Copilot"),
            ("Kimi Code CLI", "Kimi Code"),
            ("Gemini cli", "Gemini"),
            ("Codex", "Codex"),
            ("CLI Tool", "CLI Tool"),
        ] {
            assert_eq!(cli_display_name(before), after);
        }
    }

    #[test]
    fn both_connection_pages_keep_docs_action_without_repeating_a_url() {
        crate::i18n::set_language("zh-CN");
        let screen = Rect::new(0, 0, 98, 23);
        let area = Rect::new(2, 4, 94, 16);
        let footer = Rect::new(2, 21, 82, 1);
        let palette = Palette::terminal_dark();
        let mut settings = inventory();
        let provider = settings
            .acp
            .providers
            .iter_mut()
            .find(|provider| provider.id == "installed-no-acp")
            .unwrap();
        provider.doc = Some("https://example.invalid/manual".into());
        for page in [AcpPage::Acp, AcpPage::Cli] {
            settings.acp_manage.page = page;
            settings.selected = connection_rows(&settings)
                .iter()
                .position(|row| row.provider.id == "installed-no-acp")
                .unwrap();
            let mut buffer = Buffer::empty(screen);
            let view = render(&mut buffer, area, &settings, &palette, footer);
            let (row, _) = view
                .actions
                .iter()
                .find(|(_, action)| *action == AcpUiAction::Docs)
                .unwrap();
            assert!(rendered_row(&buffer, row.y)
                .replace(' ', "")
                .contains("使用说明"));
            assert!((area.y..area.bottom())
                .all(|y| !rendered_row(&buffer, y).contains("example.invalid")));
        }
        crate::i18n::set_language("en");
    }

    #[test]
    fn localized_footer_compacts_before_falling_back() {
        let controls = [
            (" U 使用说明 ", AcpUiAction::Docs, false),
            (" Enter 设为主智能体 ", AcpUiAction::SetLead, true),
            (" G 智能体协助 ", AcpUiAction::Assist, false),
        ];
        let natural = controls
            .iter()
            .map(|item| display_width(item.0))
            .sum::<u16>()
            + 2;
        let span = Rect::new(4, 18, natural - 2, 1);
        assert!(!fits_footer(span, &controls));
        let positioned = flow(span, compact_footer(span, &controls).unwrap());
        assert_eq!(positioned.len(), controls.len());
        assert!(positioned
            .iter()
            .all(|(r, _)| r.y == span.y && r.right() <= span.right()));
    }

    #[test]
    fn contextual_shortcuts_render_as_unboxed_text() {
        let palette = Palette::terminal_dark();
        let mut buffer = Buffer::empty(Rect::new(0, 0, 40, 3));
        let mut hits = Vec::new();
        let rect = Rect::new(4, 1, 16, 1);
        context_action(
            &mut buffer,
            rect,
            " Enter Set main ",
            AcpUiAction::SetLead,
            &palette,
            palette.accent,
            &mut hits,
        );
        assert_eq!(hits, vec![(rect, AcpUiAction::SetLead)]);
        let shortcut = &buffer[(rect.x + 1, rect.y)];
        assert_eq!(shortcut.symbol(), "E");
        assert_eq!(shortcut.fg, palette.accent);
        assert!(shortcut.modifier.contains(Modifier::BOLD));
        let body = &buffer[(rect.x + 7, rect.y)];
        assert_eq!(body.symbol(), "S");
        assert_eq!(body.fg, palette.text);
        assert!(!body.modifier.contains(Modifier::BOLD));
        assert_eq!(shortcut.bg, palette.panel_bg);
        assert_eq!(body.bg, palette.panel_bg);
    }

    #[test]
    fn contextual_buttons_share_the_close_row_when_they_fit() {
        let palette = Palette::terminal_dark();
        let screen = Rect::new(0, 0, 98, 23);
        let area = Rect::new(2, 4, 94, 16);
        let footer = Rect::new(2, 21, 82, 1);
        let mut settings = inventory();
        let selected = settings
            .acp
            .providers
            .iter_mut()
            .find(|provider| provider.id == "installed-no-acp")
            .unwrap();
        selected.doc = Some("https://example.invalid/help".into());
        selected.login_state = "logged-in".into();
        settings.selected = connection_rows(&settings)
            .iter()
            .position(|row| row.provider.id == "installed-no-acp")
            .unwrap();
        let mut buffer = Buffer::empty(screen);
        let wide = render(&mut buffer, area, &settings, &palette, footer);
        let expected = [AcpUiAction::Docs, AcpUiAction::SetLead, AcpUiAction::Assist];
        for action in expected {
            let (rect, _) = wide.actions.iter().find(|(_, hit)| *hit == action).unwrap();
            assert_eq!(
                rect.intersection(footer),
                *rect,
                "{action:?} overlaps the Esc area"
            );
        }
        let too_narrow = Rect::new(footer.x, footer.y, 22, 1);
        let mut buffer = Buffer::empty(screen);
        let narrow = render(&mut buffer, area, &settings, &palette, too_narrow);
        for action in expected {
            let (rect, _) = narrow
                .actions
                .iter()
                .find(|(_, hit)| *hit == action)
                .unwrap();
            assert!(rect.y < too_narrow.y || rect.intersection(too_narrow) == *rect);
            assert!(rect.right() <= area.right());
        }
        assert!(wide
            .actions
            .iter()
            .all(|(_, action)| *action != AcpUiAction::Create));
        let bottom = narrow
            .actions
            .iter()
            .find(|(_, action)| *action == AcpUiAction::Assist)
            .unwrap()
            .0;
        assert_eq!(
            (bottom.y, bottom.right()),
            (too_narrow.y, too_narrow.right())
        );
        let message = (area.y..too_narrow.y)
            .find(|y| rendered_row(&buffer, *y).contains("Connection pages"))
            .expect("instructions are visible");
        assert!(narrow
            .actions
            .iter()
            .filter(|(_, action)| expected.contains(action))
            .all(|(rect, _)| rect.y > message));
    }

    #[test]
    fn acp_controls_wrap_by_terminal_cells_and_stay_clickable() {
        let choices = vec![
            (" 1 ACP ", AcpUiAction::AcpPage, true),
            (" 2 命令行清单 ", AcpUiAction::CliPage, false),
        ];
        let area = Rect::new(2, 4, 20, 2);
        let laid_out = flow(area, choices);
        assert_eq!(laid_out.len(), 2);
        assert_eq!(laid_out[1].0.y, area.y + 1);
        assert_eq!(laid_out[1].0.width, display_width(" 2 命令行清单 "));
        assert!(laid_out
            .iter()
            .all(|(rect, _)| rect.intersection(area) == *rect));
    }

    #[test]
    fn details_wrap_chinese_and_long_executable_paths() {
        assert_eq!(wrap_lines("中文目录", 4, 2), ["中文", "目录"]);
        assert_eq!(wrap_lines("C:\\long\\path", 6, 2), ["C:\\lon", "g\\path"]);
        assert!(wrap_lines("中文", 20, 0).is_empty());
    }
}
