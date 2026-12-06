use super::*;

mod settings_overlay;
mod worktree_overlays;

#[derive(Default)]
pub(crate) struct OverlayRender {
    pub(crate) area: Rect,
    pub(crate) menu_rows: Vec<(Rect, usize)>,
    pub(crate) primary: Rect,
    pub(crate) clear: Rect,
    pub(crate) cancel: Rect,
    pub(crate) navigator_popup: Rect,
    pub(crate) navigator_search: Rect,
    pub(crate) navigator_rows: Vec<(Rect, ClientNavigatorTarget)>,
    pub(crate) navigator_scrollbar: Rect,
    pub(crate) navigator_scroll_metrics: Option<crate::pane::ScrollMetrics>,
    pub(crate) worktree_search: Rect,
    pub(crate) worktree_rows: Vec<(Rect, usize)>,
    pub(crate) help_popup: Rect,
    pub(crate) help_scrollbar: Rect,
    pub(crate) help_scroll_metrics: Option<crate::pane::ScrollMetrics>,
    pub(crate) help_max_scroll: usize,
    pub(crate) settings_popup: Rect,
    pub(crate) settings_tabs: Vec<(Rect, ClientSettingsSection)>,
    pub(crate) settings_choices: Vec<(Rect, usize)>,
    pub(in crate::client::shell) appearance_actions:
        Vec<(Rect, crate::client::shell::appearance::Action)>,
    pub(crate) acp_tab_rows: Vec<(Rect, usize)>,
    pub(crate) acp_control_rows: Vec<(Rect, usize)>,
    pub(crate) acp_actions: Vec<(Rect, AcpUiAction)>,
    pub(crate) product_announcement_scrollbar: Rect,
    pub(crate) product_announcement_scroll_metrics: Option<crate::pane::ScrollMetrics>,
    pub(crate) product_announcement_max_scroll: usize,
    pub(crate) release_notes_scrollbar: Rect,
    pub(crate) release_notes_scroll_metrics: Option<crate::pane::ScrollMetrics>,
    pub(crate) release_notes_max_scroll: usize,
    pub(crate) cursor: Option<crate::protocol::CursorState>,
}

pub(crate) fn render_client_overlay(
    b: &mut Buffer,
    o: &ClientShellOverlay,
    s: &ClientShellSnapshot,
    endpoints: &[ClientShellEndpoint],
    active_endpoint_id: &ClientEndpointId,
    k: &LiveKeybindConfig,
    p: &Palette,
) -> Option<OverlayRender> {
    if !matches!(
        o,
        ClientShellOverlay::Navigator(_)
            | ClientShellOverlay::ContextMenu(_)
            | ClientShellOverlay::GlobalMenu(_)
    ) {
        for y in b.area.y..b.area.bottom() {
            for x in b.area.x..b.area.right() {
                let c = &mut b[(x, y)];
                c.set_style(c.style().add_modifier(Modifier::DIM));
            }
        }
    }
    match o {
        ClientShellOverlay::Onboarding => render_onboarding_overlay(b, k, p),
        ClientShellOverlay::ProductAnnouncement(v) => render_product_announcement_overlay(b, v, p),
        ClientShellOverlay::ReleaseNotes(v) => {
            render_release_notes_overlay(b, v, &s.update_install_command, p)
        }
        ClientShellOverlay::Rename(v) => render_rename_overlay(b, v, p),
        ClientShellOverlay::ConfirmClose(v) => render_confirm_close_overlay(b, v, p),
        ClientShellOverlay::Help(v) => render_help_overlay(b, v, k, p),
        ClientShellOverlay::Navigator(v) => {
            render_navigator_overlay(b, v, endpoints, active_endpoint_id, p)
        }
        ClientShellOverlay::Settings(v) => {
            settings_overlay::render_settings_overlay(b, v, s.integration_updates_available, p)
        }
        ClientShellOverlay::AcpTabPicker(v) => render_acp_tab_picker(b, v, p),
        ClientShellOverlay::AcpTabControls(v) => render_acp_tab_controls(b, v, p),
        ClientShellOverlay::WorktreeCreate(v) => {
            worktree_overlays::render_worktree_create_overlay(b, v, p)
        }
        ClientShellOverlay::WorktreeOpen(v) => {
            worktree_overlays::render_worktree_open_overlay(b, v, p)
        }
        ClientShellOverlay::WorktreeRemove(v) => {
            worktree_overlays::render_worktree_remove_overlay(b, v, p)
        }
        ClientShellOverlay::ContextMenu(_) | ClientShellOverlay::GlobalMenu(_) => None,
    }
}

pub(crate) fn render_global_menu(
    buffer: &mut Buffer,
    launcher: Rect,
    menu: &ClientGlobalMenuOverlay,
    snapshot: &ClientShellSnapshot,
    palette: &Palette,
) -> Option<OverlayRender> {
    let items = super::super::global_menu::global_menu_items(snapshot);
    let screen = buffer.area;
    let width = items
        .iter()
        .map(|(label, action)| {
            display_width(label)
                + u16::from(super::super::global_menu::global_menu_item_has_badge(
                    snapshot, *action,
                )) * 2
        })
        .max()
        .unwrap_or(8)
        .saturating_add(4)
        .min(screen.width.max(1));
    let height = (items.len() as u16)
        .saturating_add(2)
        .min(screen.height.max(1));
    let x = launcher
        .x
        .clamp(screen.x, screen.right().saturating_sub(width).max(screen.x));
    let y = launcher.y.saturating_sub(height).max(screen.y);
    let rect = Rect::new(x, y, width, height);
    let modal_palette = chrome_modal_palette(palette);
    let palette = &modal_palette;
    let inner = chrome_card(buffer, rect, palette.panel_bg)?;
    let mut rows = Vec::new();
    for (index, (label, action)) in items.iter().enumerate() {
        let row_y = inner.y.saturating_add(index as u16);
        if row_y >= inner.bottom() {
            break;
        }
        let row = Rect::new(inner.x, row_y, inner.width, 1);
        let highlighted = index == menu.highlighted;
        let style = if highlighted {
            Style::default()
                .fg(palette.accent_foreground())
                .bg(palette.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(palette.text).bg(palette.panel_bg)
        };
        buffer.set_style(row, style);
        let has_badge = super::super::global_menu::global_menu_item_has_badge(snapshot, *action);
        if has_badge {
            let badge_style = if highlighted {
                style
            } else {
                Style::default()
                    .fg(palette.accent)
                    .bg(palette.panel_bg)
                    .add_modifier(Modifier::BOLD)
            };
            put_text(buffer, row.x, row.y, row.width.min(2), " ●", badge_style);
            put_text(
                buffer,
                row.x.saturating_add(2),
                row.y,
                row.width.saturating_sub(2),
                &format!(" {label}"),
                style,
            );
        } else {
            put_text(buffer, row.x, row.y, row.width, &format!(" {label}"), style);
        }
        rows.push((row, index));
    }
    Some(OverlayRender {
        area: rect,
        menu_rows: rows,
        ..OverlayRender::default()
    })
}

pub(crate) fn render_context_menu(
    buffer: &mut Buffer,
    menu: &ClientContextMenuOverlay,
    palette: &Palette,
) -> Option<OverlayRender> {
    let items = menu.items();
    let screen = buffer.area;
    let max_item_width = items
        .iter()
        .map(|item| display_width(item.label))
        .max()
        .unwrap_or(0);
    let width = max_item_width
        .saturating_add(4)
        .max(14)
        .min(screen.width.max(1));
    let height = (items.len() as u16)
        .saturating_add(2)
        .min(screen.height.max(1));
    let x = menu
        .x
        .min(screen.x.saturating_add(screen.width.saturating_sub(width)));
    let y = menu.y.min(
        screen
            .y
            .saturating_add(screen.height.saturating_sub(height)),
    );
    let rect = Rect::new(x, y, width, height);
    let modal_palette = chrome_modal_palette(palette);
    let palette = &modal_palette;
    let inner = chrome_card(buffer, rect, palette.panel_bg)?;
    let mut rows = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let row_y = inner.y.saturating_add(index as u16);
        if row_y >= inner.bottom() {
            break;
        }
        let row = Rect::new(inner.x, row_y, inner.width, 1);
        let highlighted = index == menu.highlighted;
        let style = if highlighted {
            Style::default()
                .fg(palette.accent_foreground())
                .bg(palette.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(palette.text).bg(palette.panel_bg)
        };
        buffer.set_style(row, style);
        put_text(buffer, row.x, row.y, row.width, item.label, style);
        rows.push((row, index));
    }
    Some(OverlayRender {
        area: rect,
        menu_rows: rows,
        ..OverlayRender::default()
    })
}

/// Chrome menus and settings are opaque cards rather than font-drawn frames.
pub(in crate::client::shell) fn chrome_modal_palette(base: &Palette) -> Palette {
    use ratatui::style::Color::Rgb;
    let mut card = base.clone();
    if base.has_light_background() {
        card.panel_bg = Rgb(211, 224, 244);
        card.text = Rgb(22, 36, 58);
        card.overlay1 = Rgb(54, 70, 96);
        card.overlay0 = Rgb(62, 78, 103);
        card.surface0 = Rgb(186, 203, 230);
        card.surface1 = Rgb(177, 195, 222);
    } else {
        card.panel_bg = Rgb(44, 57, 81);
        card.text = Rgb(240, 245, 254);
        card.overlay1 = Rgb(193, 206, 229);
        card.overlay0 = Rgb(177, 192, 218);
        card.surface0 = Rgb(66, 83, 113);
        card.surface1 = Rgb(76, 94, 124);
    }
    card
}

fn chrome_card(b: &mut Buffer, a: Rect, bg: ratatui::style::Color) -> Option<Rect> {
    let inner = panel_inner(a)?;
    clear_panel(b, a, bg);
    Some(inner)
}

fn panel_inner(a: Rect) -> Option<Rect> {
    (a.width >= 2 && a.height >= 2).then(|| Rect::new(a.x + 1, a.y + 1, a.width - 2, a.height - 2))
}

fn panel(
    b: &mut Buffer,
    a: Rect,
    c: ratatui::style::Color,
    bg: ratatui::style::Color,
) -> Option<Rect> {
    let inner = panel_inner(a)?;
    clear_panel(b, a, bg);
    let border = Style::default().fg(c).bg(bg);
    let right = a.right() - 1;
    let bottom = a.bottom() - 1;
    for x in a.x..=right {
        b[(x, a.y)]
            .set_symbol(if x == a.x {
                "┌"
            } else if x == right {
                "┐"
            } else {
                "─"
            })
            .set_style(border);
        b[(x, bottom)]
            .set_symbol(if x == a.x {
                "└"
            } else if x == right {
                "┘"
            } else {
                "─"
            })
            .set_style(border);
    }
    for y in a.y + 1..bottom {
        b[(a.x, y)].set_symbol("│").set_style(border);
        b[(right, y)].set_symbol("│").set_style(border);
    }
    Some(inner)
}

fn clear_panel(b: &mut Buffer, a: Rect, bg: ratatui::style::Color) {
    let background = Style::default().bg(bg);
    // A covered cell must not inherit a wide-glyph skip flag, reverse video,
    // bold, or dim from the console or sidebar it is painted on top of.
    for y in a.y..a.bottom() {
        if a.x > b.area.x && b[(a.x - 1, y)].symbol().width() > 1 {
            let outside = &mut b[(a.x - 1, y)];
            outside.set_symbol(" ");
            outside.skip = false;
        }
        if a.right() < b.area.right() && b[(a.right() - 1, y)].symbol().width() > 1 {
            let outside = &mut b[(a.right(), y)];
            outside.set_symbol(" ");
            outside.skip = false;
        }
        for x in a.x..a.right() {
            let cell = &mut b[(x, y)];
            cell.reset();
            cell.set_style(background);
        }
    }
}

#[cfg(test)]
mod chrome_card_tests {
    use super::*;
    use ratatui::style::Color;

    #[test]
    fn card_paints_opaque_padding_and_resets_previous_styles() {
        let area = Rect::new(4, 2, 18, 8);
        let mut buffer = Buffer::empty(Rect::new(0, 0, 40, 18));
        buffer[(3, 5)].set_symbol("中");
        buffer[(4, 5)].set_symbol("●").skip = true;
        buffer[(4, 5)].set_style(Style::default().add_modifier(Modifier::DIM | Modifier::REVERSED));
        assert_eq!(
            chrome_card(&mut buffer, area, Color::Blue),
            Some(Rect::new(5, 3, 16, 6))
        );
        assert_eq!(buffer[(3, 5)].symbol(), " ");
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                let cell = &buffer[(x, y)];
                assert_eq!(cell.symbol(), " ");
                assert_eq!(cell.bg, Color::Blue);
                assert!(cell.modifier.is_empty());
                assert!(!cell.skip);
            }
        }
    }

    #[test]
    fn workspace_tab_and_pane_menus_use_opaque_borderless_cards() {
        let cases = [
            ClientContextMenuTarget::Workspace {
                workspace_id: "work".into(),
                is_git: true,
                is_linked_worktree: false,
                has_worktree_children: false,
                close_group: false,
                collapsed: false,
            },
            ClientContextMenuTarget::Tab {
                tab_id: "tab".into(),
                workspace_id: "work".into(),
            },
            ClientContextMenuTarget::Pane {
                pane_id: "pane".into(),
                workspace_id: "work".into(),
                source_pane_id: None,
                has_manual_label: false,
                right_click_passthrough: false,
            },
        ];
        for target in cases {
            let menu = ClientContextMenuOverlay {
                target,
                x: 9,
                y: 2,
                highlighted: 0,
            };
            let palette = Palette::terminal_dark();
            let mut buffer = Buffer::empty(Rect::new(0, 0, 110, 30));
            let popup = render_context_menu(&mut buffer, &menu, &palette).unwrap();
            let card = chrome_modal_palette(&palette);
            assert_eq!(popup.menu_rows.len(), menu.items().len());
            for x in popup.area.x..popup.area.right() {
                let cell = &buffer[(x, popup.area.y)];
                assert_eq!(cell.symbol(), " ");
                assert_eq!(cell.bg, card.panel_bg);
            }
            let selected = popup.menu_rows[0].0;
            assert_eq!(buffer[(selected.x, selected.y)].bg, palette.accent);
        }
    }

    #[test]
    fn settings_and_shortcut_cards_have_exact_horizontal_symmetry() {
        for width in [50, 75, 76, 77, 80, 101, 120, 121] {
            let viewport = Rect::new(0, 0, width, 30);
            let card = settings_card_area(viewport).unwrap();
            assert_eq!(card.x, viewport.right() - card.right());
            assert_eq!(card.height, 22);
        }
    }

    #[test]
    fn card_text_is_readable_in_both_appearances() {
        use crate::terminal_theme::RgbColor;
        let rgb = |color| match color {
            Color::Rgb(r, g, b) => RgbColor { r, g, b },
            _ => panic!("expected RGB for card text or background"),
        };
        for base in [
            Palette::terminal_dark(),
            Palette::terminal_light(),
            Palette::terminal_blue(),
        ] {
            let card = chrome_modal_palette(&base);
            assert_ne!(card.panel_bg, base.panel_bg);
            assert_eq!(card.accent, base.accent);
            for text in [card.text, card.overlay1, card.overlay0] {
                assert!(rgb(text).contrast_ratio(rgb(card.panel_bg)) >= 4.5);
            }
        }
    }
}

// Both cards use the complete viewport, independently of sidebar widths.
fn settings_card_area(viewport: Rect) -> Option<Rect> {
    let width = 76.min(viewport.width.saturating_sub(4));
    let centered_width = width.saturating_sub((viewport.width - width) % 2);
    popup(viewport, centered_width, 22)
}

fn popup(a: Rect, w: u16, h: u16) -> Option<Rect> {
    popup_with_width_cap(a, w, h, 4)
}

fn popup_with_width_cap(a: Rect, w: u16, h: u16, width_cap: u16) -> Option<Rect> {
    let w = w.min(a.width.saturating_sub(width_cap));
    let h = h.min(a.height.saturating_sub(2));
    if w < 4 || h < 4 {
        return None;
    }
    Some(Rect::new(
        a.x + (a.width - w) / 2,
        a.y + (a.height - h) / 2,
        w,
        h,
    ))
}
fn button(b: &mut Buffer, r: Rect, t: &str, s: Style) {
    b.set_style(r, s);
    let w = display_width(t).min(r.width);
    put_text(b, r.x + (r.width - w) / 2, r.y, w, t, s)
}
fn row(i: Rect, ws: &[u16], gap: u16, off: u16) -> Vec<Rect> {
    let total = ws.iter().sum::<u16>() + gap * (ws.len().saturating_sub(1) as u16);
    let mut x = i.x + i.width.saturating_sub(total) / 2;
    ws.iter()
        .map(|w| {
            let r = Rect::new(
                x,
                i.y + off.min(i.height.saturating_sub(1)),
                (*w).min(i.width.saturating_sub(x - i.x)),
                1,
            );
            x += *w + gap;
            r
        })
        .collect()
}

fn render_acp_tab_picker(
    buffer: &mut Buffer,
    picker: &ClientAcpTabPicker,
    palette: &Palette,
) -> Option<OverlayRender> {
    use crate::i18n::tr;

    let desired = picker.choices.len().saturating_add(5).clamp(7, 20) as u16;
    let outer = popup(buffer.area, 56, desired)?;
    let inner = panel(buffer, outer, palette.accent, palette.panel_bg)?;
    let title_style = Style::default()
        .fg(palette.text)
        .add_modifier(Modifier::BOLD);
    let hint_style = Style::default().fg(palette.overlay0);
    put_text(
        buffer,
        inner.x + 1,
        inner.y,
        inner.width.saturating_sub(2),
        tr("New tab · Choose an agent", "新建标签页 · 选择智能体"),
        title_style,
    );
    let desc = if picker.loading.is_some() {
        tr("Loading local ACP agents…", "正在读取本机 ACP 智能体…")
    } else if let Some(error) = picker.error.as_deref() {
        error
    } else if picker.choices.len() == 1 {
        tr(
            "No usable ACP agents; configure one in Settings.",
            "没有可用的 ACP 智能体，请在设置里配置。",
        )
    } else {
        tr(
            "This choice applies only to this tab.",
            "选择只对这个标签页生效。",
        )
    };
    if inner.height >= 3 {
        put_text(
            buffer,
            inner.x + 1,
            inner.y + 1,
            inner.width.saturating_sub(2),
            desc,
            hint_style,
        );
    }
    let first_row = inner.y + if inner.height >= 3 { 2 } else { 1 };
    let has_footer = inner.height >= 4;
    let end_row = inner.bottom().saturating_sub(u16::from(has_footer));
    let capacity = usize::from(end_row.saturating_sub(first_row));
    let selected = picker.selected.min(picker.choices.len().saturating_sub(1));
    let start = selected.saturating_add(1).saturating_sub(capacity);
    let mut rows = Vec::new();
    for (index, choice) in picker.choices.iter().enumerate().skip(start).take(capacity) {
        let y = first_row + (index - start) as u16;
        let rect = Rect::new(inner.x, y, inner.width, 1);
        let style = if index == selected {
            Style::default()
                .fg(palette.accent_foreground())
                .bg(palette.accent)
        } else {
            Style::default().fg(palette.text).bg(palette.panel_bg)
        };
        buffer.set_style(rect, style);
        let badge = if choice.is_main {
            tr("  [main]", "  [主智能体]")
        } else {
            ""
        };
        let label = format!("{}{}", choice.label, badge);
        put_text(
            buffer,
            rect.x + 1,
            rect.y,
            rect.width.saturating_sub(2),
            &label,
            style,
        );
        rows.push((rect, index));
    }
    let mut cancel = Rect::default();
    if has_footer {
        let footer = end_row;
        let label = tr("Esc cancel", "Esc 取消");
        let cwidth = display_width(label).min(inner.width);
        let gap = if inner.width.saturating_sub(cwidth) > 3 {
            2
        } else {
            0
        };
        cancel = Rect::new(inner.right().saturating_sub(cwidth), footer, cwidth, 1);
        put_text(buffer, cancel.x, cancel.y, cancel.width, label, hint_style);
        let help = tr(
            "↑↓ Choose  Enter open  S shell",
            "↑↓ 选择  Enter 打开  S 普通终端",
        );
        put_text(
            buffer,
            inner.x + 1,
            footer,
            inner.width.saturating_sub(cwidth + gap + 1),
            help,
            hint_style,
        );
    }
    Some(OverlayRender {
        area: outer,
        acp_tab_rows: rows,
        cancel,
        ..OverlayRender::default()
    })
}

fn render_release_notes_overlay(
    b: &mut Buffer,
    notes: &crate::app::state::ReleaseNotesState,
    install_command: &str,
    p: &Palette,
) -> Option<OverlayRender> {
    let outer = popup(
        b.area,
        crate::ui::RELEASE_NOTES_MODAL_SIZE.0,
        crate::ui::RELEASE_NOTES_MODAL_SIZE.1,
    )?;
    let inner = panel(b, outer, p.accent, p.panel_bg)?;
    if inner.height < 8 || inner.width < 20 {
        return Some(OverlayRender {
            area: outer,
            ..OverlayRender::default()
        });
    }

    let stack = crate::ui::modal_stack_areas(inner, 2, 1, 0, 1);
    let title_area = Rect::new(
        stack.header.x.saturating_add(1),
        stack.header.y,
        stack.header.width.saturating_sub(2),
        1,
    );
    let subtitle_area = Rect::new(
        stack.header.x.saturating_add(1),
        stack.header.y.saturating_add(1),
        stack.header.width.saturating_sub(2),
        1,
    );
    let base = Style::default()
        .bg(p.panel_bg)
        .remove_modifier(Modifier::DIM);
    put_text(
        b,
        title_area.x,
        title_area.y,
        title_area.width,
        &format!("v{}", notes.version),
        base.fg(p.text).add_modifier(Modifier::BOLD),
    );
    put_text(
        b,
        subtitle_area.x,
        subtitle_area.y,
        subtitle_area.width,
        if notes.preview {
            crate::i18n::tr("update ready", "更新已就绪")
        } else {
            crate::i18n::tr("what's new in this release", "本次更新内容")
        },
        base.fg(p.overlay1),
    );
    let close = crate::ui::release_notes_close_button_rect(Rect::new(
        stack.header.x,
        stack.header.y,
        stack.header.width,
        1,
    ));
    button(
        b,
        close,
        crate::i18n::tr(" esc close ", " Esc 关闭 "),
        Style::default()
            .fg(p.accent_foreground())
            .bg(p.accent)
            .add_modifier(Modifier::BOLD)
            .remove_modifier(Modifier::DIM),
    );

    let body = stack.content;
    let lines = crate::ui::release_notes_display_lines(notes, install_command, p);
    let metrics = crate::ui::release_notes_scroll_metrics(notes, install_command, body, p);
    let max_scroll = metrics.max_offset_from_bottom;
    let scroll = usize::from(notes.scroll).min(max_scroll);
    let track = crate::ui::release_notes_scrollbar_rect(body, metrics);
    let text_area = track
        .map(|_| Rect::new(body.x, body.y, body.width.saturating_sub(1), body.height))
        .unwrap_or(body);
    let paragraph = ratatui::widgets::Paragraph::new(
        lines.into_iter().map(|(_, line)| line).collect::<Vec<_>>(),
    )
    .wrap(ratatui::widgets::Wrap { trim: false })
    .scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0));
    ratatui::widgets::Widget::render(paragraph, text_area, b);
    if let Some(track) = track {
        crate::ui::render_scrollbar_buffer(b, metrics, track, p.overlay0, p.overlay1, "▐");
    }

    if let Some(footer_area) = stack.footer {
        let footer_line = ratatui::text::Line::from(vec![
            ratatui::text::Span::styled(crate::i18n::tr(" scroll ", " 滚动 "), base.fg(p.overlay0)),
            ratatui::text::Span::styled(crate::i18n::tr("wheel ↑↓", "滚轮 ↑↓"), base.fg(p.text)),
            ratatui::text::Span::styled("  ·  ", base.fg(p.overlay0)),
            ratatui::text::Span::styled(crate::i18n::tr("close", "关闭"), base.fg(p.overlay0)),
            ratatui::text::Span::styled(
                crate::i18n::tr(" esc / enter ", " Esc / Enter "),
                base.fg(p.text),
            ),
        ]);
        ratatui::widgets::Widget::render(
            ratatui::widgets::Paragraph::new(footer_line),
            footer_area,
            b,
        );
    }

    Some(OverlayRender {
        area: outer,
        primary: close,
        release_notes_scrollbar: track.unwrap_or_default(),
        release_notes_scroll_metrics: Some(metrics),
        release_notes_max_scroll: max_scroll,
        ..OverlayRender::default()
    })
}

fn render_product_announcement_overlay(
    b: &mut Buffer,
    announcement: &crate::app::state::ProductAnnouncementState,
    p: &Palette,
) -> Option<OverlayRender> {
    let outer = popup(
        b.area,
        crate::ui::PRODUCT_ANNOUNCEMENT_MODAL_SIZE.0,
        crate::ui::PRODUCT_ANNOUNCEMENT_MODAL_SIZE.1,
    )?;
    let inner = panel(b, outer, p.accent, p.panel_bg)?;
    if inner.height < 8 || inner.width < 20 {
        return Some(OverlayRender {
            area: outer,
            ..OverlayRender::default()
        });
    }

    let stack = crate::ui::modal_stack_areas(inner, 2, 1, 0, 1);
    let title_area = Rect::new(
        stack.header.x.saturating_add(1),
        stack.header.y,
        stack.header.width.saturating_sub(2),
        1,
    );
    let subtitle_area = Rect::new(
        stack.header.x.saturating_add(1),
        stack.header.y.saturating_add(1),
        stack.header.width.saturating_sub(2),
        1,
    );
    let base = Style::default()
        .bg(p.panel_bg)
        .remove_modifier(Modifier::DIM);
    put_text(
        b,
        title_area.x,
        title_area.y,
        title_area.width,
        &announcement.title,
        base.fg(p.text).add_modifier(Modifier::BOLD),
    );
    let subtitle = if announcement.preview {
        crate::i18n::tr("product announcement preview", "产品公告预览")
    } else {
        crate::i18n::tr("product announcement", "产品公告")
    };
    put_text(
        b,
        subtitle_area.x,
        subtitle_area.y,
        subtitle_area.width,
        &format!("{subtitle} · v{}", announcement.version),
        base.fg(p.overlay1),
    );
    let close = crate::ui::release_notes_close_button_rect(Rect::new(
        stack.header.x,
        stack.header.y,
        stack.header.width,
        1,
    ));
    button(
        b,
        close,
        crate::i18n::tr(" esc close ", " Esc 关闭 "),
        Style::default()
            .fg(p.accent_foreground())
            .bg(p.accent)
            .add_modifier(Modifier::BOLD)
            .remove_modifier(Modifier::DIM),
    );

    let body = stack.content;
    let lines = crate::ui::product_announcement_display_lines(announcement, p);
    let metrics = crate::ui::product_announcement_scroll_metrics(announcement, body, p);
    let max_scroll = metrics.max_offset_from_bottom;
    let scroll = usize::from(announcement.scroll).min(max_scroll);
    let track = crate::ui::release_notes_scrollbar_rect(body, metrics);
    let text_area = track
        .map(|_| Rect::new(body.x, body.y, body.width.saturating_sub(1), body.height))
        .unwrap_or(body);
    let paragraph = ratatui::widgets::Paragraph::new(
        lines.into_iter().map(|(_, line)| line).collect::<Vec<_>>(),
    )
    .wrap(ratatui::widgets::Wrap { trim: false })
    .scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0));
    ratatui::widgets::Widget::render(paragraph, text_area, b);
    if let Some(track) = track {
        crate::ui::render_scrollbar_buffer(b, metrics, track, p.overlay0, p.overlay1, "▐");
    }

    if let Some(footer_area) = stack.footer {
        let footer_line = ratatui::text::Line::from(vec![
            ratatui::text::Span::styled(crate::i18n::tr(" scroll ", " 滚动 "), base.fg(p.overlay0)),
            ratatui::text::Span::styled(crate::i18n::tr("wheel ↑↓", "滚轮 ↑↓"), base.fg(p.text)),
            ratatui::text::Span::styled("  ·  ", base.fg(p.overlay0)),
            ratatui::text::Span::styled(crate::i18n::tr("close", "关闭"), base.fg(p.overlay0)),
            ratatui::text::Span::styled(
                crate::i18n::tr(" esc / enter ", " Esc / Enter "),
                base.fg(p.text),
            ),
        ]);
        ratatui::widgets::Widget::render(
            ratatui::widgets::Paragraph::new(footer_line),
            footer_area,
            b,
        );
    }

    Some(OverlayRender {
        area: outer,
        primary: close,
        product_announcement_scrollbar: track.unwrap_or_default(),
        product_announcement_scroll_metrics: Some(metrics),
        product_announcement_max_scroll: max_scroll,
        ..OverlayRender::default()
    })
}

fn render_onboarding_overlay(
    b: &mut Buffer,
    k: &LiveKeybindConfig,
    p: &Palette,
) -> Option<OverlayRender> {
    let prefix = k.primary_prefix_label();
    let hint_width = display_width("  ")
        + display_width(&prefix)
        + display_width(crate::ui::onboarding_prefix_suffix())
        + display_width(crate::ui::ONBOARDING_HELP_LABEL)
        + display_width(crate::ui::onboarding_help_suffix());
    let outer = popup_with_width_cap(b.area, (hint_width + 5).max(64), 16, 3)?;
    let inner = panel(b, outer, p.accent, p.panel_bg)?;
    if inner.height < 11 {
        return Some(OverlayRender {
            area: outer,
            ..OverlayRender::default()
        });
    }
    let stack = crate::ui::modal_stack_areas(inner, 2, 0, 1, 1);
    let base = Style::default()
        .bg(p.panel_bg)
        .remove_modifier(Modifier::DIM);
    let title = base.fg(p.text).add_modifier(Modifier::BOLD);
    let muted = base.fg(p.overlay0);
    let text = base.fg(p.overlay1);
    let accent = base.fg(p.accent).add_modifier(Modifier::BOLD);

    put_text(
        b,
        stack.header.x,
        stack.header.y,
        stack.header.width,
        crate::ui::ONBOARDING_TITLE,
        title,
    );
    put_text(
        b,
        stack.header.x,
        stack.header.y.saturating_add(1),
        stack.header.width,
        crate::ui::onboarding_subtitle(),
        muted,
    );

    let content = stack.content;
    for (offset, line) in crate::ui::onboarding_description().iter().enumerate() {
        put_text(
            b,
            content.x,
            content.y.saturating_add(offset as u16),
            content.width,
            line,
            text,
        );
    }

    let key_y = content.y.saturating_add(4);
    let mut key_x = content.x;
    for (value, style) in [
        ("  ", base),
        (prefix.as_str(), accent),
        (crate::ui::onboarding_prefix_suffix(), text),
        (crate::ui::ONBOARDING_HELP_LABEL, accent),
        (crate::ui::onboarding_help_suffix(), text),
    ] {
        let width = display_width(value);
        put_text(
            b,
            key_x,
            key_y,
            content.right().saturating_sub(key_x),
            value,
            style,
        );
        key_x = key_x.saturating_add(width);
    }
    put_text(
        b,
        content.x,
        content.y.saturating_add(5),
        content.width,
        if super::actions::acp_native_tabs_mode() {
            "  1. 选择语言 / Choose language → CLI → ACP"
        } else {
            crate::ui::onboarding_next()
        },
        text,
    );

    let primary = crate::ui::onboarding_welcome_continue_rect(stack.actions.unwrap_or_default());
    button(
        b,
        primary,
        crate::i18n::tr(" ↵ continue ", " ↵ 继续 "),
        Style::default()
            .fg(p.accent_foreground())
            .bg(p.accent)
            .add_modifier(Modifier::BOLD)
            .remove_modifier(Modifier::DIM),
    );
    Some(OverlayRender {
        area: outer,
        primary,
        ..OverlayRender::default()
    })
}

fn render_rename_overlay(
    b: &mut Buffer,
    v: &ClientRenameOverlay,
    p: &Palette,
) -> Option<OverlayRender> {
    let q = popup(b.area, 56, 7)?;
    let i = panel(b, q, p.accent, p.panel_bg)?;
    put_text(
        b,
        i.x,
        i.y,
        i.width,
        v.title,
        Style::default()
            .fg(p.text)
            .bg(p.panel_bg)
            .add_modifier(Modifier::BOLD),
    );
    let input = Rect::new(i.x, i.y + 2, i.width, 1);
    b.set_style(input, Style::default().fg(p.text).bg(p.surface0));
    let cursor = text_editor::render(
        b,
        Rect::new(input.x + 1, input.y, input.width.saturating_sub(1), 1),
        &v.input,
        Style::default().fg(p.text).bg(p.surface0),
    );
    let rs = row(i, &[8, 10, 12], 2, 3);
    let [save, clear, cancel] = rs.as_slice() else {
        return None;
    };
    button(
        b,
        *save,
        crate::i18n::tr(" ↵ save ", " ↵ 保存 "),
        Style::default()
            .fg(p.accent_foreground())
            .bg(p.accent)
            .add_modifier(Modifier::BOLD),
    );
    let n = Style::default()
        .fg(p.text)
        .bg(p.surface0)
        .add_modifier(Modifier::BOLD);
    button(b, *clear, crate::i18n::tr(" ^c clear ", " ^C 清空 "), n);
    button(b, *cancel, crate::i18n::tr(" esc cancel ", " Esc 取消 "), n);
    Some(OverlayRender {
        area: q,
        primary: *save,
        clear: *clear,
        cancel: *cancel,
        navigator_popup: Rect::default(),
        navigator_search: Rect::default(),
        navigator_rows: Vec::new(),
        worktree_search: Rect::default(),
        worktree_rows: Vec::new(),
        cursor,
        ..OverlayRender::default()
    })
}

fn render_navigator_overlay(
    b: &mut Buffer,
    n: &ClientNavigatorOverlay,
    endpoints: &[ClientShellEndpoint],
    active_endpoint_id: &ClientEndpointId,
    p: &Palette,
) -> Option<OverlayRender> {
    let a = b.area;
    let width = a.width.saturating_sub(4).min(116);
    let height = a.height.saturating_sub(2).min(42);
    if width < 4 || height < 9 {
        return None;
    }
    let q = Rect::new(
        a.x + (a.width - width) / 2,
        a.y + (a.height - height) / 2,
        width,
        height,
    )
    .intersection(a);
    let i = panel(b, q, p.accent, p.panel_bg)?;
    put_text(
        b,
        q.x + 2,
        q.y,
        q.width.saturating_sub(4),
        crate::i18n::tr(" Go to ", " 跳转到 "),
        Style::default().fg(p.accent).bg(p.panel_bg),
    );
    let rows = super::aggregate_navigation::navigator_rows(endpoints, active_endpoint_id, n);
    let search = if n.search_focused {
        " / ".to_owned()
    } else if let Some(f) = n.filter {
        format!(
            " / {}",
            match f {
                ClientNavigatorFilter::Blocked => crate::i18n::tr("blocked", "受阻"),
                ClientNavigatorFilter::Working => crate::i18n::tr("working", "进行中"),
                ClientNavigatorFilter::Idle => crate::i18n::tr("idle", "空闲"),
                ClientNavigatorFilter::Done => crate::i18n::tr("done", "已完成"),
            }
        )
    } else if n.query.is_empty() {
        crate::i18n::tr(" / search agents and terminals", " / 搜索智能体和终端").to_owned()
    } else {
        format!(" / {}", n.query)
    };
    let terminal_count = rows
        .iter()
        .filter(|row| matches!(row.target, ClientNavigatorTarget::Pane { .. }))
        .count();
    let count = format!(
        "{terminal_count} {}",
        if terminal_count == 1 {
            crate::i18n::tr("terminal", "终端")
        } else {
            crate::i18n::tr("terminals", "终端")
        }
    );
    put_text(
        b,
        i.x,
        i.y,
        i.width.saturating_sub(display_width(&count) + 1),
        &search,
        Style::default()
            .fg(if n.search_focused { p.text } else { p.overlay0 })
            .bg(p.panel_bg),
    );
    let cursor = if n.search_focused {
        text_editor::render(
            b,
            Rect::new(
                i.x + 3,
                i.y,
                i.width.saturating_sub(4 + display_width(&count)),
                1,
            ),
            &n.query,
            Style::default().fg(p.text).bg(p.panel_bg),
        )
    } else {
        None
    };
    put_right_text(
        b,
        i,
        i.y,
        &count,
        Style::default().fg(p.overlay0).bg(p.panel_bg),
    );
    put_text(
        b,
        i.x,
        i.y + 1,
        i.width,
        &"─".repeat(i.width as usize),
        Style::default().fg(p.surface1).bg(p.panel_bg),
    );
    let body = Rect::new(i.x, i.y + 2, i.width, i.height.saturating_sub(5));
    let selected = super::aggregate_navigation::navigator_selected_index(&rows, n).unwrap_or(0);
    let max = rows.len().saturating_sub(body.height as usize);
    let scroll = n
        .scroll
        .max(selected.saturating_sub(body.height.saturating_sub(1) as usize))
        .min(selected)
        .min(max);
    let metrics = crate::pane::ScrollMetrics {
        offset_from_bottom: max.saturating_sub(scroll),
        max_offset_from_bottom: max,
        viewport_rows: usize::from(body.height),
    };
    let scrollbar =
        (max > 0 && body.width > 1).then_some(Rect::new(body.right() - 1, body.y, 1, body.height));
    let row_width = body.width.saturating_sub(u16::from(scrollbar.is_some()));
    let mut row_hits = Vec::new();
    if rows.is_empty() {
        put_text(
            b,
            body.x,
            body.y,
            body.width,
            crate::i18n::tr(
                " No matching agents or terminals",
                " 没有匹配的智能体或终端",
            ),
            Style::default().fg(p.overlay0).bg(p.panel_bg),
        );
    }
    for (ix, r) in rows
        .iter()
        .enumerate()
        .skip(scroll)
        .take(body.height as usize)
    {
        let rect = Rect::new(body.x, body.y + (ix - scroll) as u16, row_width, 1);
        row_hits.push((rect, r.target.clone()));
        let st = if r.stale {
            Style::default()
                .fg(p.overlay0)
                .bg(if ix == selected {
                    p.surface0
                } else {
                    p.panel_bg
                })
                .add_modifier(Modifier::DIM)
        } else if ix == selected {
            Style::default()
                .fg(p.accent_foreground())
                .bg(p.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
                .fg(
                    if matches!(r.target, ClientNavigatorTarget::Machine { .. }) {
                        p.subtext0
                    } else {
                        p.text
                    },
                )
                .bg(p.panel_bg)
        };
        let is_pane = matches!(r.target, ClientNavigatorTarget::Pane { .. });
        let connector = if !is_pane {
            ""
        } else if rows
            .get(ix + 1)
            .is_some_and(|next| matches!(next.target, ClientNavigatorTarget::Pane { .. }))
        {
            "├─ "
        } else {
            "└─ "
        };
        let padding = u16::from(r.depth.saturating_sub(u8::from(is_pane))) * 2 + 1;
        let connector_x = rect.x + padding;
        let indent = format!("{:width$}{connector}", "", width = usize::from(padding));
        let current = if r.current { "◆ " } else { "" };
        let status = r.status.map(status_dot).unwrap_or_default();
        let status_separator = if status.is_empty() { "" } else { " " };
        let label = format!("{indent}{current}{status}{status_separator}{}", r.label);
        let st = if r.status.is_none() {
            st.add_modifier(Modifier::BOLD)
        } else {
            st
        };
        b.set_style(rect, st);
        let columns = if r.status.is_some() {
            if rect.width >= 64 {
                24
            } else if rect.width >= 36 {
                12
            } else {
                0
            }
        } else {
            0
        };
        put_text(
            b,
            rect.x,
            rect.y,
            rect.width.saturating_sub(columns),
            &label,
            st,
        );
        if is_pane {
            put_text(
                b,
                connector_x,
                rect.y,
                rect.right().saturating_sub(connector_x).min(2),
                connector,
                if r.stale || ix == selected {
                    st
                } else {
                    st.fg(p.overlay0)
                },
            );
        }
        if let Some(status) = r.status {
            let prefix = format!("{indent}{current}");
            let status_style = if r.stale || ix == selected {
                st
            } else {
                Style::default().fg(status_color(status, p)).bg(p.panel_bg)
            };
            put_text(
                b,
                rect.x.saturating_add(display_width(&prefix)),
                rect.y,
                display_width(status_dot(status)),
                status_dot(status),
                status_style,
            );
            let meta_style = if r.stale || ix == selected {
                st
            } else {
                st.fg(p.overlay0)
            };
            if columns > 0 {
                put_text(
                    b,
                    rect.right() - columns + 1,
                    rect.y,
                    11,
                    r.agent
                        .as_deref()
                        .unwrap_or(crate::i18n::tr("terminal", "终端")),
                    meta_style,
                );
            }
            if columns == 24 {
                put_text(
                    b,
                    rect.right() - 11,
                    rect.y,
                    11,
                    if r.agent.is_some() {
                        localized_status_text(status)
                    } else {
                        crate::i18n::tr("shell", "命令行")
                    },
                    meta_style,
                );
            }
        }
        let machine_status = match &r.target {
            ClientNavigatorTarget::Machine { endpoint_id } if !endpoint_id.is_local() => endpoints
                .iter()
                .find(|endpoint| &endpoint.endpoint_id == endpoint_id)
                .map(|endpoint| endpoint.status),
            _ => None,
        };
        if let Some(status) = machine_status {
            let (glyph, state, color) = endpoint_status_presentation(status, p);
            let signal = if status == ClientEndpointStatus::Online {
                glyph.to_owned()
            } else {
                format!("{glyph} {state}")
            };
            let signal_style = if ix == selected {
                st
            } else {
                Style::default()
                    .fg(color)
                    .bg(p.panel_bg)
                    .add_modifier(if r.stale {
                        Modifier::DIM
                    } else {
                        Modifier::empty()
                    })
            };
            put_right_text(b, rect, rect.y, &signal, signal_style);
        } else if r.status.is_none() && !r.meta.is_empty() {
            let label_width = display_width(&label).min(rect.width);
            let meta = Rect::new(
                rect.x.saturating_add(label_width).saturating_add(1),
                rect.y,
                rect.width.saturating_sub(label_width.saturating_add(1)),
                1,
            );
            put_right_text(b, meta, rect.y, &r.meta, st)
        }
    }
    if let Some(track) = scrollbar {
        crate::ui::render_scrollbar_buffer(b, metrics, track, p.overlay0, p.overlay1, "▐");
    }
    if let Some(r) = rows.get(selected) {
        put_text(
            b,
            i.x,
            i.bottom() - 3,
            i.width,
            &format!(" {}", r.detail),
            Style::default().fg(p.subtext0).bg(p.panel_bg),
        );
        put_text(
            b,
            i.x,
            i.bottom() - 2,
            i.width,
            &format!(" {}", r.meta),
            Style::default().fg(p.overlay0).bg(p.panel_bg),
        );
    }
    put_text(
        b,
        i.x,
        i.bottom() - 1,
        i.width,
        if n.search_focused {
            crate::i18n::tr(
                " search type · move ↑↓/ctrl+n/p · open enter · back esc",
                " 输入以搜索 · ↑↓/Ctrl+N/P 移动 · Enter 打开 · Esc 返回",
            )
        } else {
            crate::i18n::tr(" ↑↓/j/k rows · ←→ workspace · / search · a/b/w/i/d filter · enter open · esc close", " ↑↓/j/k 选行 · ←→ 工作区 · / 搜索 · a/b/w/i/d 筛选 · Enter 打开 · Esc 关闭")
        },
        Style::default().fg(p.overlay0).bg(p.panel_bg),
    );
    Some(OverlayRender {
        area: q,
        primary: Rect::default(),
        clear: Rect::default(),
        cancel: Rect::default(),
        navigator_popup: q,
        navigator_search: Rect::new(i.x, i.y, i.width, 1),
        navigator_rows: row_hits,
        navigator_scrollbar: scrollbar.unwrap_or_default(),
        navigator_scroll_metrics: Some(metrics),
        worktree_search: Rect::default(),
        worktree_rows: Vec::new(),
        cursor,
        ..OverlayRender::default()
    })
}

fn help_lines(
    keybinds: &LiveKeybindConfig,
    query: &str,
    palette: &Palette,
) -> Vec<(usize, ratatui::text::Line<'static>)> {
    use ratatui::text::{Line, Span};

    let groups = crate::input::filter_keybind_help_groups(
        crate::input::keybind_help_groups(&keybinds.keybinds, &keybinds.prefix),
        query,
    );
    let key_width = groups
        .iter()
        .flat_map(|(_, entries)| {
            entries
                .iter()
                .map(|(key, _)| usize::from(display_width(key)))
        })
        .max()
        .unwrap_or(8);
    if groups.is_empty() {
        let message = crate::i18n::tr(" no matching keybinds", " 没有匹配的快捷键");
        return vec![(
            usize::from(display_width(message)),
            Line::from(Span::styled(
                message,
                Style::default().fg(palette.overlay1).bg(palette.panel_bg),
            )),
        )];
    }

    let mut lines = Vec::new();
    for (group, entries) in groups {
        lines.push((
            usize::from(display_width(group)) + 1,
            Line::from(Span::styled(
                format!(" {group}"),
                Style::default()
                    .fg(palette.accent)
                    .bg(palette.panel_bg)
                    .add_modifier(Modifier::BOLD),
            )),
        ));
        for (key, label) in entries {
            let padding = key_width.saturating_sub(usize::from(display_width(&key)));
            let padded_key = format!(" {key}{} ", " ".repeat(padding));
            let width =
                usize::from(display_width(&padded_key)) + usize::from(display_width(&label));
            lines.push((
                width,
                Line::from(vec![
                    Span::styled(
                        padded_key,
                        Style::default()
                            .fg(palette.mauve)
                            .bg(palette.panel_bg)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        label.into_owned(),
                        Style::default().fg(palette.text).bg(palette.panel_bg),
                    ),
                ]),
            ));
        }
        lines.push((0, Line::raw("")));
    }
    lines
}

fn render_help_overlay(
    b: &mut Buffer,
    h: &ClientHelpOverlay,
    k: &LiveKeybindConfig,
    p: &Palette,
) -> Option<OverlayRender> {
    use ratatui::widgets::{Paragraph, Widget, Wrap};

    let q = settings_card_area(b.area)?;
    let card = chrome_modal_palette(p);
    let p = &card;
    let i = chrome_card(b, q, p.panel_bg)?;
    if i.width < 20 || i.height < 6 {
        return None;
    }
    put_text(
        b,
        i.x,
        i.y,
        i.width,
        crate::i18n::tr("keybinds", "快捷键"),
        Style::default()
            .fg(p.text)
            .bg(p.panel_bg)
            .add_modifier(Modifier::BOLD),
    );
    let close = Rect::new(i.right() - 13, i.y, 13, 1);
    button(
        b,
        close,
        if h.search_focused {
            crate::i18n::tr(" esc back ", " Esc 返回 ")
        } else {
            crate::i18n::tr(" esc close ", " Esc 关闭 ")
        },
        Style::default()
            .fg(p.accent_foreground())
            .bg(p.accent)
            .add_modifier(Modifier::BOLD),
    );
    let sy = i.y + 1;
    put_text(
        b,
        i.x,
        sy,
        i.width,
        &if h.search_focused {
            " / ".to_owned()
        } else {
            crate::i18n::tr(
                " / press / to filter by command or shortcut",
                " / 按 / 按命令或快捷键筛选",
            )
            .to_owned()
        },
        Style::default()
            .fg(if h.search_focused { p.text } else { p.overlay0 })
            .bg(p.panel_bg),
    );
    let cursor = if h.search_focused {
        text_editor::render(
            b,
            Rect::new(i.x + 3, sy, i.width.saturating_sub(3), 1),
            &h.query,
            Style::default().fg(p.text).bg(p.panel_bg),
        )
    } else {
        None
    };

    let body = Rect::new(i.x, i.y + 3, i.width, i.height.saturating_sub(5));
    let lines = help_lines(k, &h.query, p);
    let viewport_rows = usize::from(body.height.max(1));
    let wrapped_rows = |width: u16| {
        let width = usize::from(width.max(1));
        lines
            .iter()
            .map(|(line_width, _)| line_width.max(&1).div_ceil(width))
            .sum::<usize>()
    };
    let needs_scrollbar = wrapped_rows(body.width) > viewport_rows;
    let text_area = if needs_scrollbar {
        Rect::new(body.x, body.y, body.width.saturating_sub(1), body.height)
    } else {
        body
    };
    let total_rows = wrapped_rows(text_area.width);
    let max_scroll = total_rows.saturating_sub(viewport_rows);
    let scroll = h.scroll.min(max_scroll);
    let metrics = crate::pane::ScrollMetrics {
        offset_from_bottom: max_scroll.saturating_sub(scroll),
        max_offset_from_bottom: max_scroll,
        viewport_rows,
    };
    let scrollbar = needs_scrollbar.then_some(Rect::new(
        body.right().saturating_sub(1),
        body.y,
        1,
        body.height,
    ));
    Widget::render(
        Paragraph::new(lines.into_iter().map(|(_, line)| line).collect::<Vec<_>>())
            .wrap(Wrap { trim: false })
            .scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0)),
        text_area,
        b,
    );
    if let Some(track) = scrollbar {
        if let Some(thumb) = crate::ui::scrollbar_thumb(metrics, track) {
            for y in track.y..track.bottom() {
                b[(track.x, y)]
                    .set_symbol("▐")
                    .set_style(Style::default().fg(p.overlay0).bg(p.panel_bg));
            }
            for y in thumb.top..thumb.top.saturating_add(thumb.len) {
                b[(track.x, y)]
                    .set_symbol("▐")
                    .set_style(Style::default().fg(p.overlay1).bg(p.panel_bg));
            }
        }
    }

    put_text(
        b,
        i.x,
        i.bottom() - 1,
        i.width,
        if h.search_focused {
            crate::i18n::tr(
                " edit ←→/home/end · kill ^u/^k · yank ^y · scroll ↑↓ · back esc",
                " ←→/Home/End 编辑 · ^U/^K 剪切 · ^Y 粘贴 · ↑↓ 滚动 · Esc 返回",
            )
        } else {
            crate::i18n::tr(
                " search / · scroll j/k/↑↓/pgup/pgdn · close esc/enter",
                " / 搜索 · j/k/↑↓/PgUp/PgDn 滚动 · Esc/Enter 关闭",
            )
        },
        Style::default().fg(p.overlay0).bg(p.panel_bg),
    );
    Some(OverlayRender {
        area: q,
        cancel: close,
        help_popup: q,
        help_scrollbar: scrollbar.unwrap_or_default(),
        help_scroll_metrics: Some(metrics),
        help_max_scroll: max_scroll,
        cursor,
        ..OverlayRender::default()
    })
}
fn render_confirm_close_overlay(
    b: &mut Buffer,
    c: &ClientConfirmCloseOverlay,
    p: &Palette,
) -> Option<OverlayRender> {
    let q = popup(b.area, 64, 6)?;
    let i = panel(b, q, p.red, p.panel_bg)?;
    put_text(
        b,
        i.x,
        i.y,
        i.width,
        &format!(" {}", c.title),
        Style::default()
            .fg(p.red)
            .bg(p.panel_bg)
            .add_modifier(Modifier::BOLD),
    );
    put_text(
        b,
        i.x,
        i.y + 1,
        i.width,
        &format!(" {}", c.detail),
        Style::default().fg(p.text).bg(p.panel_bg),
    );
    let rs = row(i, &[13, 12], 2, 3);
    let [ok, cancel] = rs.as_slice() else {
        return None;
    };
    button(
        b,
        *ok,
        crate::i18n::tr(" ↵ confirm ", " ↵ 确认 "),
        Style::default()
            .fg(p.fill_foreground())
            .bg(p.red)
            .add_modifier(Modifier::BOLD),
    );
    button(
        b,
        *cancel,
        crate::i18n::tr(" esc cancel ", " Esc 取消 "),
        Style::default()
            .fg(p.text)
            .bg(p.surface0)
            .add_modifier(Modifier::BOLD),
    );
    Some(OverlayRender {
        area: q,
        primary: *ok,
        clear: Rect::default(),
        cancel: *cancel,
        navigator_popup: Rect::default(),
        navigator_search: Rect::default(),
        navigator_rows: Vec::new(),
        worktree_search: Rect::default(),
        worktree_rows: Vec::new(),
        cursor: None,
        ..OverlayRender::default()
    })
}

fn render_acp_tab_controls(
    buffer: &mut Buffer,
    controls: &ClientAcpTabControls,
    palette: &Palette,
) -> Option<OverlayRender> {
    use crate::i18n::tr;
    let area = buffer.area;
    if area.width < 10 || area.height < 6 {
        return None;
    }
    let count = controls.rows().count();
    let width = area.width.min(64);
    let height = area.height.min(count.saturating_add(6).clamp(7, 19) as u16);
    let x = controls.anchor.x.min(area.right().saturating_sub(width));
    let y = controls
        .anchor
        .y
        .saturating_sub(height)
        .max(area.y)
        .min(area.bottom().saturating_sub(height));
    let outer = Rect::new(x, y, width, height);
    let inner = panel(buffer, outer, palette.accent, palette.panel_bg)?;
    let normal = Style::default().fg(palette.text).bg(palette.panel_bg);
    let dim = Style::default().fg(palette.overlay0).bg(palette.panel_bg);
    let active = Style::default()
        .fg(palette.accent_foreground())
        .bg(palette.accent);
    put_text(
        buffer,
        inner.x,
        inner.y,
        inner.width,
        tr(
            " Effort / model · current tab ",
            " 推理强度 / 模型 · 当前标签页 ",
        ),
        normal.add_modifier(Modifier::BOLD),
    );
    let summary = controls.summary().unwrap_or_default();
    put_text(buffer, inner.x, inner.y + 1, inner.width, &summary, dim);
    let footer_y = inner.bottom().saturating_sub(1);
    let footer = Rect::new(inner.x, footer_y, inner.width, 1);
    put_text(
        buffer,
        footer.x,
        footer.y,
        footer.width,
        tr(" Close (Esc) ", " \u{5173}\u{95ed} (Esc) "),
        dim,
    );
    let message_y = footer_y.saturating_sub(1);
    let message = if controls.loading.is_some() {
        tr(
            " Waiting for the agent…",
            " \u{6b63}\u{5728}\u{7b49}\u{5f85}\u{667a}\u{80fd}\u{4f53}\u{2026}",
        )
    } else if let Some(message) = controls.feedback.as_deref() {
        message
    } else if count == 0 {
        tr(" The agent does not advertise model or effort options.", " \u{8be5}\u{667a}\u{80fd}\u{4f53}\u{4e0d}\u{63d0}\u{4f9b}\u{6a21}\u{578b}\u{6216}\u{63a8}\u{7406}\u{9009}\u{9879}\u{3002}")
    } else if !controls.has_effort() {
        tr(
            " This ACP exposes model settings but no reasoning levels.",
            " 此 ACP 未提供推理强度选项。",
        )
    } else {
        tr(
            " Select to apply immediately.",
            " \u{9009}\u{4e2d}\u{540e}\u{7acb}\u{5373}\u{5e94}\u{7528}\u{3002}",
        )
    };
    // A very short terminal can only show the title, summary and footer.
    if message_y > inner.y + 1 {
        put_text(buffer, inner.x, message_y, inner.width, message, dim);
    }
    let row_top = inner.y + 2;
    let visible = usize::from(message_y.saturating_sub(row_top));
    let skip = (controls.selected + 1).saturating_sub(visible);
    let mut hits = Vec::new();
    for (i, (label, current)) in controls.rows().enumerate().skip(skip).take(visible) {
        let row = Rect::new(inner.x, row_top + (i - skip) as u16, inner.width, 1);
        let style = if i == controls.selected {
            active
        } else {
            normal
        };
        buffer.set_style(row, style);
        let marker = if current { "\u{2713}" } else { " " };
        put_text(
            buffer,
            row.x,
            row.y,
            row.width,
            &format!(" {marker} {label}"),
            style,
        );
        hits.push((row, i));
    }
    Some(OverlayRender {
        area: outer,
        cancel: footer,
        acp_control_rows: hits,
        ..OverlayRender::default()
    })
}
