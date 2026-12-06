//! Native settings view for ACP registration and the separate CLI inventory.
use super::*;
use crate::client::shell::settings::{connection_rows, integration_needs_install};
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
        (_, false) => return (tr("Not connected", "未接入"), palette.overlay1),
        (_, true) => return (tr("None", "未接入"), palette.overlay1),
    };
    (label, palette.accent)
}

fn status_login(state: &str, palette: &Palette) -> (&'static str, ratatui::style::Color) {
    match state {
        "logged-in" => (tr("Signed in", "已登录"), palette.green),
        "logged-out" => (tr("Not signed in", "未登录"), palette.yellow),
        "missing" => (tr("Not installed", "未安装"), palette.overlay1),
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
    if settings.acp_manage.busy.is_none() {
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
        render_confirm(buffer, area, settings, palette, &mut view);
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
        let overview = if manage.setup && acp_page {
            tr(
                "3. Connect ACP, then select Set main.",
                "3. 接入 ACP 或适配器，再选择「设为主智能体」。",
            )
            .to_owned()
        } else if manage.setup {
            tr(
                "2. Sign in to your CLI, then select 1 ACP.",
                "2. 登录要用作主智能体的 CLI，然后选择「1 ACP」。",
            )
            .to_owned()
        } else if acp_page {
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

    let mut controls = Vec::new();
    if !busy && !mini {
        if selected_provider.is_some_and(|provider| provider.doc.is_some()) {
            controls.push((
                tr(" U Instructions ", " U 使用说明 "),
                AcpUiAction::Docs,
                false,
            ));
        }
        if !acp_page
            && !manage.remote_hooks
            && selected_provider.is_some_and(|p| p.can_login && p.login_state == "logged-in")
        {
            controls.push((
                tr(" O Sign out ", " O 退出登录 "),
                AcpUiAction::Logout,
                false,
            ));
        } else if !manage.remote_hooks
            && selected_provider
                .is_some_and(|provider| provider.can_login && provider.login_state != "logged-in")
        {
            controls.push((tr(" S Sign in ", " S 登录 "), AcpUiAction::Login, false));
        }
        if acp_page {
            if let Some(provider) = selected_provider {
                let ready = matches!(provider.acp_state.as_str(), "configured" | "verified");
                if provider.can_create && !ready {
                    controls.push((
                        tr(" C Create ACP ", " C 一键创建 ACP "),
                        AcpUiAction::Create,
                        true,
                    ));
                }
                if ready
                    && (manage.setup
                        || settings.acp.adapter.as_deref() != Some(provider.id.as_str()))
                {
                    controls.push((
                        tr(" Enter Set main ", " Enter 设为主智能体 "),
                        AcpUiAction::SetLead,
                        true,
                    ));
                }
                if !manage.remote_hooks && provider.cli_state == "installed" && !ready {
                    controls.push((
                        tr(" G Agent-assisted ", " G 智能体协助 "),
                        AcpUiAction::Assist,
                        false,
                    ));
                }
            }
            controls.push((
                tr(" A Add manually ", " A 手动添加 "),
                AcpUiAction::Manual,
                false,
            ));
        } else if let Some(provider) = selected_provider {
            if !manage.remote_hooks && provider.download.is_some() {
                let label = if provider.cli_state == "missing"
                    && provider.download_mode.as_deref() == Some("npm")
                {
                    tr(" D Install CLI ", " D 一键安装 ")
                } else {
                    tr(" D Official download ", " D 官方下载 ")
                };
                controls.push((label, AcpUiAction::Download, true));
            }
        }
        if !acp_page && !settings.installing_integrations {
            if let Some(hook) = selected
                .and_then(|row| row.integration)
                .filter(|hook| integration_needs_install(hook))
            {
                let title = if hook.state == crate::api::schema::IntegrationState::Outdated {
                    tr(" H Update hooks ", " H 更新集成 ")
                } else {
                    tr(" H Install hooks ", " H 安装集成 ")
                };
                controls.push((title, AcpUiAction::InstallHook, true));
            }
        }
        controls.push(if acp_page {
            (tr(" R Scan ACP ", " R 扫描 ACP "), AcpUiAction::Scan, false)
        } else {
            (
                tr(" R Scan CLI ", " R 扫描CLI "),
                AcpUiAction::Refresh,
                false,
            )
        });
    }
    let footer_controls = compact_footer(footer, &controls);
    let buttons_in_footer = footer_controls.is_some();
    let max_button_rows = area.bottom().saturating_sub(y + 2).min(3);
    let planned = if let Some(footer_controls) = footer_controls {
        flow(footer, footer_controls)
    } else {
        flow(Rect::new(area.x, 0, area.width, max_button_rows), controls)
    };
    // Buttons sharing the Esc row do not reduce the space available for list or details.
    let button_height = if buttons_in_footer {
        0
    } else {
        planned.last().map_or(0, |(rect, _)| rect.y + 1)
    };

    let mut details_lines = Vec::new();
    if details {
        if let Some(provider) = selected_provider {
            if !acp_page
                && provider.cli_state == "installed"
                && !matches!(provider.login_state.as_str(), "logged-in" | "logged-out")
            {
                details_lines.push((
                    tr(
                        "No sign-in evidence from this CLI.",
                        "此 CLI 未提供可识别的登录状态。",
                    )
                    .into(),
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
    let message = if busy {
        Some(tr("Working…", "处理中…"))
    } else if !acp_page && settings.installing_integrations {
        Some(tr("Installing Herdr hooks…", "正在安装 Herdr 集成…"))
    } else if !acp_page && settings.loading_integrations {
        Some(tr("Refreshing Herdr hooks…", "正在刷新 Herdr 集成…"))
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
        area.bottom().saturating_sub(y + button_height + 2).min(2)
    };
    let message_lines = wrap_lines(message.unwrap_or(""), area.width, message_rows);
    let message_height = message_lines.len() as u16;
    let detail_budget = area
        .bottom()
        .saturating_sub(y.saturating_add(button_height + message_height + 2))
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
    let reserved = button_height + message_height + wrapped_details.len() as u16;
    let list_height = area.bottom().saturating_sub(y).saturating_sub(reserved);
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
                tr(
                    " No detected local CLI. Press R to scan.",
                    " 未检测到本机 CLI。按 R 扫描。",
                )
            } else {
                tr(" No entries. Press R to refresh.", " 没有条目。按 R 刷新。")
            },
            style(palette, palette.overlay1),
        );
    }
    let compact = area.width < 36;
    let standard_login_width = ["logged-in", "logged-out", "missing"]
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
            format!("{} · {status} ", tr("Main", "主"))
        } else {
            format!("{status} ")
        };
        let sty = choice_style(selected, palette);
        buffer.set_style(row, sty);
        let login_state = if acp_page {
            &provider.login_state
        } else {
            super::settings::cli_status(provider).0
        };
        let (mut login, login_color) = status_login(login_state, palette);
        if compact && !crate::i18n::is_zh() {
            login = match login_state {
                "logged-in" => "In",
                "logged-out" => "Out",
                "missing" => "Absent",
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
    for (mut rect, (label, action, _)) in planned {
        if !buttons_in_footer {
            rect.y += y;
        }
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
        .or_else(|| busy.then(|| tr("Working…", "处理中…")))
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
    view: &mut AcpView,
) {
    let busy = settings.acp_manage.busy.is_some();
    let proposal = settings.acp_manage.proposal.as_ref();
    let rows = connection_rows(settings);
    let provider = rows.get(settings.selected).map(|row| row.provider.as_ref());
    let name = provider.map_or("", |p| p.name.as_str());
    let target = proposal.map_or(name, |p| p.id.as_str());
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
            let lead = proposal.and_then(|p| p.args.first()).map_or_else(
                || tr("not configured", "未配置").to_owned(),
                |id| display_name(id),
            );
            (
                tr(" Ask the main agent for help?", " 请求主智能体协助？"),
                format!(
                    "{} {subject}  ·  {} {lead}\n{}",
                    tr("Target:", "目标："), tr("Main agent:", "主智能体："),
                    tr("Read-only official lookup and ACP proposal only. No changes or installation.",
                       "只查阅官方资料并提出 ACP 接入方案，不修改配置或安装。"),
                ),
                tr(" Enter Request ", " Enter 请求 "),
            )
        }
        Some(AcpUiAction::Download) if npm => (
            tr(
                " Install the provider’s CLI package?",
                " 安装该智能体的 CLI 软件包？",
            ),
            format!("{name} · {download}"),
            tr(" Enter Install ", " Enter 安装 "),
        ),
        Some(AcpUiAction::Download) => (
            tr(
                " Open the provider’s official download page?",
                " 打开该智能体的官方下载页？",
            ),
            format!("{name} · {download}"),
            tr(" Enter Open ", " Enter 打开 "),
        ),
        Some(AcpUiAction::Create) => (
            tr(" Configure this ACP adapter?", " 配置此 ACP 适配器？"),
            format!(
                "{target} · {}{}",
                tr(
                    "This adds the adapter to your Herdr settings.",
                    "此操作会将适配器加入 Herdr 设置。"
                ),
                proposal
                    .filter(|p| !p.command.is_empty())
                    .map_or_else(String::new, |p| format!(
                        "\n{} {}",
                        p.command,
                        serde_json::to_string(&p.args).unwrap_or_default()
                    ))
            ),
            tr(" Enter Create ", " Enter 创建 "),
        ),
        Some(AcpUiAction::InstallWrapper) => (
            tr(
                " Install the official ACP adapter?",
                " 安装官方 ACP 适配器？",
            ),
            format!(
                "{target} · {}",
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
        || settings.acp_manage.confirm == Some(AcpUiAction::Create) && proposal.is_some();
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
    if busy {
        return;
    }
    let y = url_y + url_rows;
    let confirmation = Rect::new(area.x, y, area.width, area.bottom().saturating_sub(y));
    actions(
        buffer,
        flow(
            confirmation,
            vec![
                (accept, AcpUiAction::Accept, true),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn inventory() -> ClientSettingsOverlay {
        ClientSettingsOverlay {
            section: ClientSettingsSection::Connections,
            selected: 0,
            appearance_editor: Default::default(),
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
            acp_manage: AcpManage::default(),
        }
    }

    fn rendered_row(buffer: &Buffer, y: u16) -> String {
        (buffer.area.x..buffer.area.right())
            .map(|x| buffer[(x, y)].symbol())
            .collect()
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
        assert!(main.contains("Main · Native ACP"));
        assert!(main.contains("Signed in"));
        assert!(!main.contains("Verified"));
        assert!(result
            .actions
            .iter()
            .any(|(_, action)| *action == AcpUiAction::Create));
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
    fn connections_offer_login_and_refresh_only_for_vetted_eligible_cli() {
        let area = Rect::new(0, 0, 95, 18);
        let mut settings = inventory();
        settings.acp.providers[1].can_login = true;
        settings.acp_manage.page = AcpPage::Cli;
        settings.selected = 0;
        let mut buffer = Buffer::empty(area);
        let palette = Palette::terminal_dark();
        let result = render(&mut buffer, area, &settings, &palette, Rect::default());
        assert!(result
            .actions
            .iter()
            .any(|(_, action)| *action == AcpUiAction::Logout));
        assert!(result
            .actions
            .iter()
            .any(|(_, action)| *action == AcpUiAction::Refresh));
        assert!((area.y..area.bottom()).any(|y| rendered_row(&buffer, y).contains("Scan CLI")));
        assert!(result
            .actions
            .iter()
            .any(|(_, action)| *action == AcpUiAction::AcpPage));
        settings.selected = 2;
        let result = render(&mut buffer, area, &settings, &palette, Rect::default());
        assert!(!result
            .actions
            .iter()
            .any(|(_, action)| *action == AcpUiAction::Login));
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
            .any(|(_, action)| *action == AcpUiAction::InstallHook));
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
        assert_eq!((logged_in, logged_out, unknown), ("已登录", "未登录", ""));
    }

    #[test]
    fn confirmation_exposes_only_accept_or_cancel() {
        let area = Rect::new(0, 0, 76, 18);
        let mut settings = inventory();
        settings.acp_manage.confirm = Some(AcpUiAction::Create);
        let mut buffer = Buffer::empty(area);
        let result = render(
            &mut buffer,
            area,
            &settings,
            &Palette::terminal_dark(),
            Rect::default(),
        );
        assert!(result.choices.is_empty());
        assert_eq!(
            result
                .actions
                .iter()
                .map(|(_, action)| *action)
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
            (" S 登录 ", AcpUiAction::Login, false),
            (" C 一键创建 ACP ", AcpUiAction::Create, true),
            (" A 新建ACP ", AcpUiAction::Manual, false),
            (" R 扫描 ACP ", AcpUiAction::Scan, false),
        ];
        let span = Rect::new(4, 18, 62, 1);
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
        selected.can_login = true;
        settings.selected = connection_rows(&settings)
            .iter()
            .position(|row| row.provider.id == "installed-no-acp")
            .unwrap();
        let mut buffer = Buffer::empty(screen);
        let wide = render(&mut buffer, area, &settings, &palette, footer);
        let expected = [
            AcpUiAction::Docs,
            AcpUiAction::Login,
            AcpUiAction::Create,
            AcpUiAction::Manual,
            AcpUiAction::Scan,
        ];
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
            assert_eq!(
                rect.intersection(area),
                *rect,
                "{action:?} needs an inline fallback"
            );
        }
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
