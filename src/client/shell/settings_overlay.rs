use super::settings::{is_protected_theme_preset, theme_choices, theme_label};
use super::*;
use crate::client::shell::appearance::{self, Page};
use crate::i18n::tr;

#[path = "acp_settings_view.rs"]
mod acp_settings_view;

fn choice_style(selected: bool, palette: &Palette) -> Style {
    if selected {
        Style::default()
            .fg(palette.accent_foreground())
            .bg(palette.accent)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(palette.text).bg(palette.panel_bg)
    }
}

fn draw_choice(
    buffer: &mut Buffer,
    rect: Rect,
    label: &str,
    selected: bool,
    current: bool,
    palette: &Palette,
) {
    let style = choice_style(selected, palette);
    buffer.set_style(rect, style);
    let marker = if selected { ">" } else { " " };
    let current = if current { " ✓" } else { "" };
    put_text(
        buffer,
        rect.x,
        rect.y,
        rect.width,
        &format!(" {marker} {label}{current}"),
        style,
    );
}

fn footer_shortcut(buffer: &mut Buffer, rect: Rect, label: &str, palette: &Palette) {
    let style = Style::default().fg(palette.text).bg(palette.panel_bg);
    put_text(buffer, rect.x, rect.y, rect.width, label, style);
    let key = label.split_whitespace().next().unwrap_or("");
    let width = display_width(key);
    if width > 0 {
        let prefix = display_width(&label[..label.len() - label.trim_start().len()]);
        put_text(
            buffer,
            rect.x + prefix,
            rect.y,
            width,
            key,
            style.fg(palette.accent).add_modifier(Modifier::BOLD),
        );
    }
}

pub(super) fn render_settings_overlay(
    buffer: &mut Buffer,
    settings: &ClientSettingsOverlay,
    integration_updates_available: bool,
    palette: &Palette,
) -> Option<OverlayRender> {
    let acp_manager = settings.section == ClientSettingsSection::Connections;
    let acp_exclusive =
        acp_manager && (settings.acp_manage.blocking() || settings.acp_manage.edit.is_some());
    let acp_confirm = acp_manager && settings.acp_manage.confirm.is_some();
    let popup = settings_card_area(buffer.area)?;
    let modal_palette = chrome_modal_palette(palette);
    let palette = &modal_palette;
    let inner = chrome_card(buffer, popup, palette.panel_bg)?;
    if inner.width < 20 || inner.height < 8 {
        return None;
    }
    let close_label = tr(" esc close ", " Esc 关闭 ");
    let close_width = display_width(close_label);
    let action_footer = if acp_exclusive {
        Rect::default()
    } else if acp_confirm {
        Rect::new(inner.x, inner.bottom() - 1, inner.width, 1)
    } else {
        Rect::new(
            inner.x,
            inner.bottom() - 1,
            inner.width.saturating_sub(close_width + 2),
            1,
        )
    };

    put_text(
        buffer,
        inner.x,
        inner.y,
        inner.width,
        tr(" settings", " 设置"),
        Style::default()
            .fg(palette.text)
            .bg(palette.panel_bg)
            .add_modifier(Modifier::BOLD),
    );

    let language_saving = settings.language_save.is_some();
    let integration_badge = integration_updates_available
        || settings
            .integrations
            .iter()
            .any(|integration| integration.state == crate::api::schema::IntegrationState::Outdated);
    let mut tab_x = inner.x;
    let mut tab_y = inner.y + 1;
    let mut tab_hits = Vec::new();
    for section in ClientSettingsSection::ALL {
        let badge = *section == ClientSettingsSection::Connections && integration_badge;
        let label = if badge {
            format!(" ● {} ", section.label())
        } else {
            format!(" {} ", section.label())
        };
        let width = display_width(&label).min(inner.width);
        if tab_x.saturating_add(width) > inner.right() {
            tab_x = inner.x;
            tab_y += 1;
        }
        let rect = Rect::new(tab_x, tab_y, width, 1);
        let active = *section == settings.section.tab_section();
        let style = if active {
            Style::default()
                .fg(palette.accent_foreground())
                .bg(palette.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(palette.overlay1).bg(palette.panel_bg)
        };
        buffer.set_style(rect, style);
        put_text(buffer, rect.x, rect.y, rect.width, &label, style);
        if badge && !active {
            put_text(
                buffer,
                rect.x.saturating_add(1),
                rect.y,
                rect.width.saturating_sub(1).min(2),
                "● ",
                Style::default()
                    .fg(palette.accent)
                    .bg(palette.panel_bg)
                    .add_modifier(Modifier::BOLD),
            );
        }
        tab_hits.push((rect, *section));
        tab_x = tab_x.saturating_add(width.saturating_add(1));
    }

    let mut content = Rect::new(
        inner.x,
        tab_y + 3,
        inner.width,
        inner.bottom().saturating_sub(tab_y + 6),
    );
    if settings.section.is_notification() {
        let mut x = inner.x;
        let mut y = tab_y + 2;
        for &page in ClientSettingsSection::NOTIFICATION_PAGES {
            let label = format!(" {} ", page.notification_label());
            let width = display_width(&label).min(inner.width);
            if x.saturating_add(width) > inner.right() {
                x = inner.x;
                y += 1;
            }
            if y >= inner.bottom().saturating_sub(2) {
                break;
            }
            let rect = Rect::new(x, y, width, 1);
            let style = if page == settings.section {
                choice_style(true, palette)
            } else {
                Style::default().fg(palette.overlay1).bg(palette.panel_bg)
            };
            put_text(buffer, x, y, width, &label, style);
            tab_hits.push((rect, page));
            x = x.saturating_add(width + 1);
        }
        let bottom = content.bottom();
        content.y = y.saturating_add(2).min(bottom);
        content.height = bottom.saturating_sub(content.y);
    }
    if settings.section == ClientSettingsSection::Communication {
        let y = tab_y + 2;
        let footer_height = settings
            .communication
            .footer_height(inner.width)
            .min(inner.bottom().saturating_sub(y + 2));
        let footer_y = inner.bottom().saturating_sub(footer_height);
        let body = Rect::new(inner.x, y, inner.width, footer_y.saturating_sub(y));
        let footer = Rect::new(inner.x, footer_y, inner.width, footer_height);
        let communication = crate::client::shell::communication_settings::draw(
            buffer,
            body,
            footer,
            &settings.communication,
            palette,
        );
        return Some(OverlayRender {
            area: popup,
            settings_popup: popup,
            settings_tabs: if settings.communication.exclusive() {
                Vec::new()
            } else {
                tab_hits
            },
            acp_actions: communication.actions,
            cancel: communication.cancel,
            cursor: communication.cursor,
            ..OverlayRender::default()
        });
    }

    let mut choice_hits = Vec::new();
    let mut appearance_hits = Vec::new();
    let mut appearance_cursor = None;
    let mut acp_view = acp_settings_view::AcpView::default();
    match settings.section {
        ClientSettingsSection::Communication => unreachable!("handled above"),
        ClientSettingsSection::Theme => {
            let rect = Rect::new(content.x, content.y.saturating_sub(1), content.width, 1);
            appearance::draw_page_tabs(
                buffer,
                rect,
                &settings.appearance_editor,
                palette,
                &mut appearance_hits,
            );
            let content = Rect::new(
                content.x,
                content.y + 1,
                content.width,
                content.height.saturating_sub(1),
            );
            if settings.appearance_editor.page != Page::Presets
                || settings.appearance_editor.prompt.is_some()
            {
                appearance_cursor = appearance::draw(
                    buffer,
                    content,
                    &settings.appearance_editor,
                    &settings.appearance,
                    palette,
                    &mut appearance_hits,
                );
            } else {
                let visible = usize::from(content.height);
                let scroll = settings.selected.saturating_sub(visible.saturating_sub(1));
                let themes = theme_choices(&settings.appearance);
                for (visible_index, (index, name)) in themes
                    .into_iter()
                    .enumerate()
                    .skip(scroll)
                    .take(visible)
                    .enumerate()
                {
                    let rect = Rect::new(
                        content.x,
                        content.y + visible_index as u16,
                        content.width,
                        1,
                    );
                    draw_choice(
                        buffer,
                        rect,
                        &theme_label(name, &settings.appearance),
                        index == settings.selected,
                        name == crate::config::canonical_theme_name(&settings.original_theme_name)
                            .unwrap_or(&settings.original_theme_name),
                        palette,
                    );
                    choice_hits.push((rect, index));
                }
            }
        }
        ClientSettingsSection::Indicators => {
            render_choice_section(
                buffer,
                content,
                tr("agent status indicators", "智能体状态图标"),
                tr(
                    "choose color dots or distinct symbols for each state",
                    "用彩色圆点或不同图标区分智能体状态",
                ),
                &[
                    tr("color dots", "彩色圆点"),
                    tr("distinct symbols", "不同符号"),
                ],
                1,
                settings.selected,
                palette,
                &mut choice_hits,
            );
            render_indicator_previews(buffer, &choice_hits, settings.selected, palette);
        }
        ClientSettingsSection::Sound => {
            render_choice_section(
                buffer,
                content,
                tr("sound alerts", "声音提醒"),
                tr(
                    "play sounds when agents change state in background",
                    "后台智能体切换状态时播放提示音",
                ),
                &[tr("on", "开启"), tr("off", "关闭")],
                1,
                settings.selected,
                palette,
                &mut choice_hits,
            );
        }
        ClientSettingsSection::Toast => {
            render_choice_section(
                buffer,
                content,
                tr("notification popups", "弹窗通知"),
                tr(
                    "choose where background popup notifications should appear",
                    "选择后台通知的显示位置",
                ),
                &[
                    tr("off", "关闭"),
                    tr("in Herdr-ACP", "在 Herdr-ACP 内"),
                    tr("via terminal", "通过终端"),
                    tr("via system", "通过系统"),
                ],
                1,
                settings.selected,
                palette,
                &mut choice_hits,
            );
        }
        ClientSettingsSection::Connections => {
            let y = tab_y + 2;
            let area = Rect::new(
                content.x,
                y,
                content.width,
                inner.bottom().saturating_sub(y + 2),
            );
            acp_view = acp_settings_view::render(buffer, area, settings, palette, action_footer);
            choice_hits.append(&mut acp_view.choices);
        }
        ClientSettingsSection::AcpLanguage => {
            let items = ["简体中文", "English"];
            let current = Some(usize::from(settings.acp.language == "en"));
            put_text(
                buffer,
                content.x,
                content.y,
                content.width,
                tr("Language switch", "语言切换"),
                Style::default()
                    .fg(palette.text)
                    .bg(palette.panel_bg)
                    .add_modifier(Modifier::BOLD),
            );
            put_text(
                buffer,
                content.x,
                content.y + 1,
                content.width,
                tr(
                    "Apply the selected language everywhere",
                    "将所选语言应用到全局",
                ),
                Style::default().fg(palette.overlay1).bg(palette.panel_bg),
            );
            let visible = usize::from(content.height.saturating_sub(3));
            let scroll = settings.selected.saturating_sub(visible.saturating_sub(1));
            for (row, (index, item)) in items
                .iter()
                .enumerate()
                .skip(scroll)
                .take(visible)
                .enumerate()
            {
                let rect = Rect::new(content.x, content.y + 3 + row as u16, content.width, 1);
                draw_choice(
                    buffer,
                    rect,
                    item,
                    index == settings.selected,
                    Some(index) == current,
                    palette,
                );
                choice_hits.push((rect, index));
            }
            if let Some(message) = &settings.acp_message {
                let y = content.y + 3 + items.len() as u16;
                if y < content.bottom() {
                    put_text(
                        buffer,
                        content.x,
                        y,
                        content.width,
                        message,
                        Style::default().fg(palette.overlay1).bg(palette.panel_bg),
                    );
                }
            }
        }
    }

    let theme = settings.section == ClientSettingsSection::Theme;
    let language = settings.section == ClientSettingsSection::AcpLanguage;
    let prompt = theme && settings.appearance_editor.prompt.is_some();
    let presets = theme && !prompt && settings.appearance_editor.page == Page::Presets;
    let show_primary = !language_saving && (prompt || (!acp_manager && !theme));
    let primary_label = if prompt {
        tr(" Enter save ", " Enter 保存 ")
    } else {
        tr(" Enter apply ", " Enter 应用 ")
    };
    let labels = if show_primary {
        vec![display_width(primary_label), display_width(close_label)]
    } else {
        vec![display_width(close_label)]
    };
    let buttons = row(inner, &labels, 2, inner.height.saturating_sub(1));
    let (primary, close) = if show_primary {
        let primary = buttons[0];
        footer_shortcut(buffer, primary, primary_label, palette);
        (primary, buttons[1])
    } else {
        (Rect::default(), buttons[0])
    };
    let close = if acp_exclusive || acp_confirm || language_saving {
        Rect::default()
    } else {
        let close = if acp_manager || presets {
            Rect::new(inner.right() - close_width, action_footer.y, close_width, 1)
        } else {
            close
        };
        footer_shortcut(buffer, close, close_label, palette);
        close
    };
    put_text(
        buffer,
        inner.x,
        inner.bottom().saturating_sub(2),
        inner.width,
        if language_saving {
            tr(" Saving language", " 正在保存语言")
        } else if acp_manager && settings.acp_manage.blocking() {
            ""
        } else if acp_manager && settings.acp_manage.edit.is_some() {
            tr(
                " Tab Field | Enter Save | Esc Cancel",
                " Tab 切换字段 | Enter 保存 | Esc 取消",
            )
        } else if acp_manager {
            ""
        } else if prompt {
            ""
        } else if theme {
            tr(
                " Up/Down Select | 1/2 Theme pages | Tab Settings section",
                " Up/Down 选择 | 1/2 切换主题分页 | Tab 切换设置选项卡",
            )
        } else if settings.section.is_notification() {
            tr(
                " Up/Down Select | 1/2/3 Notification pages | Tab Settings section",
                " Up/Down 选择 | 1/2/3 切换通知分页 | Tab 切换设置选项卡",
            )
        } else {
            tr(
                " Up/Down select  tab section",
                " Up/Down 选择  Tab 切换选项卡",
            )
        },
        Style::default().fg(palette.overlay1).bg(palette.panel_bg),
    );

    if presets {
        let can_delete = theme_choices(&settings.appearance)
            .get(settings.selected)
            .is_some_and(|id| !is_protected_theme_preset(id));
        let mut x = inner.x;
        let actions = [
            (
                tr(" G Agent assist ", " G 智能体协助 "),
                appearance::Action::CreatePrompt,
            ),
            (
                tr(" R Rename ", " R 重命名 "),
                appearance::Action::RenamePreset,
            ),
            (
                tr(" Del Delete ", " Del 删除 "),
                appearance::Action::RemovePreset,
            ),
        ];
        for (label, action) in actions {
            if (choice_hits.is_empty() && !matches!(action, appearance::Action::CreatePrompt))
                || (matches!(action, appearance::Action::RemovePreset) && !can_delete)
            {
                continue;
            }
            let width = display_width(label);
            if x + width > close.x {
                break;
            }
            let rect = Rect::new(x, close.y, width, 1);
            footer_shortcut(buffer, rect, label, palette);
            appearance_hits.push((rect, action));
            x += width + 1;
        }
    }
    Some(OverlayRender {
        area: popup,
        // The language Enter cap is a keyboard hint, not an automatic mouse action.
        primary: if language { Rect::default() } else { primary },
        cancel: close,
        settings_popup: popup,
        settings_tabs: if acp_exclusive || language_saving {
            Vec::new()
        } else {
            tab_hits
        },
        settings_choices: if language_saving {
            Vec::new()
        } else {
            choice_hits
        },
        appearance_actions: appearance_hits,
        acp_actions: acp_view.actions,
        cursor: appearance_cursor.or(acp_view.cursor),
        ..OverlayRender::default()
    })
}

fn render_choice_section(
    buffer: &mut Buffer,
    area: Rect,
    title: &str,
    description: &str,
    choices: &[&str],
    heading_gap: u16,
    selected: usize,
    palette: &Palette,
    hits: &mut Vec<(Rect, usize)>,
) {
    put_text(
        buffer,
        area.x,
        area.y,
        area.width,
        title,
        Style::default()
            .fg(palette.text)
            .bg(palette.panel_bg)
            .add_modifier(Modifier::BOLD),
    );
    put_text(
        buffer,
        area.x,
        area.y + 1,
        area.width,
        description,
        Style::default().fg(palette.overlay1).bg(palette.panel_bg),
    );
    for (index, choice) in choices.iter().enumerate() {
        let y = area.y + 2 + heading_gap + index as u16;
        if y >= area.bottom() {
            break;
        }
        let rect = Rect::new(area.x, y, area.width, 1);
        draw_choice(buffer, rect, choice, index == selected, false, palette);
        hits.push((rect, index));
    }
}

fn render_indicator_previews(
    buffer: &mut Buffer,
    rows: &[(Rect, usize)],
    selected: usize,
    palette: &Palette,
) {
    use crate::api::schema::AgentStatus;
    use crate::config::StatusIndicatorStyle;

    for &(row, index) in rows {
        let style = if index == 0 {
            StatusIndicatorStyle::Dots
        } else {
            StatusIndicatorStyle::Symbols
        };
        for (slot, status) in [
            AgentStatus::Blocked,
            AgentStatus::Working,
            AgentStatus::Done,
            AgentStatus::Idle,
            AgentStatus::Unknown,
        ]
        .into_iter()
        .enumerate()
        {
            // These symbols can occupy two console cells in East Asian fonts.
            // Keep room for a wide glyph and don't let it overpaint its neighbor.
            let x = row.x.saturating_add(22 + slot as u16 * 3);
            if x.saturating_add(2) > row.right() {
                break;
            }
            let mut color = choice_style(index == selected, palette);
            if index != selected {
                color = color.fg(status_color(status, palette));
            }
            put_text(buffer, x, row.y, 2, status_icon(status, style), color);
        }
    }
}

#[cfg(test)]
mod localized_theme_tests {
    use super::*;

    #[test]
    fn curated_presets_are_named_and_keep_the_requested_order() {
        let appearance = crate::client::shell::appearance::Appearance::default();
        let variants = theme_choices(&appearance);
        let expected = [
            "终端深色",
            "终端浅色",
            "终端蓝色",
            "草莓印象",
            "橙子印象",
            "香蕉印象",
            "牛油果印象",
            "蓝莓印象",
            "葡萄印象",
        ];
        assert_eq!(variants.len(), expected.len());
        assert!(variants.iter().all(|id| Palette::from_name(id).is_some()));
        crate::i18n::set_language("zh-CN");
        assert_eq!(
            variants
                .iter()
                .map(|id| theme_label(id, &appearance))
                .collect::<Vec<_>>(),
            expected
        );
        crate::i18n::set_language("en");
        assert_eq!(theme_label(variants[2], &appearance), "Terminal Blue");
        assert_eq!(theme_label(variants[8], &appearance), "Grape Impression");
        assert_eq!(
            Palette::from_name(variants[2]).unwrap().panel_bg,
            ratatui::style::Color::Rgb(1, 36, 86)
        );
    }
}
