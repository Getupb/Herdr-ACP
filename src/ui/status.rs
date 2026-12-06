use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Widget},
};

use crate::{
    app::state::{CopyFeedback, Palette},
    config::ToastClipboardPosition,
};

pub(crate) fn copy_feedback_rect(
    area: Rect,
    feedback: &CopyFeedback,
    offset_rows: u16,
    position: ToastClipboardPosition,
) -> Rect {
    if area.is_empty() {
        return Rect::default();
    }

    let content_width = super::text::display_width(&feedback.message)
        .saturating_add(4)
        .min(usize::from(u16::MAX)) as u16;
    let width = content_width.min(area.width);
    let height = 3u16.min(area.height);
    let x = match position {
        ToastClipboardPosition::TopLeft | ToastClipboardPosition::BottomLeft => area.x,
        ToastClipboardPosition::TopCenter | ToastClipboardPosition::BottomCenter => {
            area.x + area.width.saturating_sub(width) / 2
        }
        ToastClipboardPosition::TopRight | ToastClipboardPosition::BottomRight => {
            area.x + area.width.saturating_sub(width)
        }
    };
    let y = match position {
        ToastClipboardPosition::TopLeft
        | ToastClipboardPosition::TopCenter
        | ToastClipboardPosition::TopRight => area.y + offset_rows.min(area.height),
        ToastClipboardPosition::BottomLeft
        | ToastClipboardPosition::BottomCenter
        | ToastClipboardPosition::BottomRight => {
            area.y + area.height.saturating_sub(height + offset_rows)
        }
    };
    Rect::new(x, y, width, height)
}

pub(crate) fn render_copy_feedback_buffer(
    buffer: &mut Buffer,
    area: Rect,
    feedback: &CopyFeedback,
    offset_rows: u16,
    position: ToastClipboardPosition,
    palette: &Palette,
) -> Rect {
    let feedback_area = copy_feedback_rect(area, feedback, offset_rows, position);
    if feedback_area.is_empty() {
        return feedback_area;
    }

    Clear.render(feedback_area, buffer);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(palette.green))
        .style(Style::default().bg(palette.panel_bg));
    let inner = block.inner(feedback_area);
    block.render(feedback_area, buffer);

    if inner.height == 0 {
        return feedback_area;
    }

    let text = Line::from(vec![
        Span::styled("●", Style::default().fg(palette.green).bg(palette.panel_bg)),
        Span::raw(" "),
        Span::styled(
            &feedback.message,
            Style::default()
                .fg(palette.text)
                .bg(palette.panel_bg)
                .add_modifier(Modifier::BOLD),
        ),
    ]);
    Paragraph::new(text).render(inner, buffer);
    feedback_area
}

/// Snapshot and API diagnostics are intentionally canonical. Translate the
/// known banner structure on every draw, so connected endpoints and an open
/// session both follow the *displaying client's* current language.
fn diagnostic_text(line: &str, zh: bool) -> std::borrow::Cow<'_, str> {
    use std::borrow::Cow;
    if !zh {
        return Cow::Borrowed(line);
    }
    let (lead, payload) = [
        ("client + endpoint: ", "客户端和端点："),
        ("client: ", "客户端："),
        ("endpoint: ", "端点："),
    ]
    .into_iter()
    .find_map(|(en, zh)| line.strip_prefix(en).map(|s| (zh, s)))
    .unwrap_or(("", line));
    if let Some(summary) = payload.strip_suffix("; herdr config check") {
        let (target, impact) = [
            (" unreadable; using defaults", " 无法读取，已使用默认设置"),
            (" invalid; using defaults", " 无效，已使用默认设置"),
            (
                " unreadable; keeping current config",
                " 无法读取，已保留当前配置",
            ),
            (" invalid; keeping current config", " 无效，已保留当前配置"),
            (" has unknown keys", " 含有未知配置项"),
        ]
        .into_iter()
        .find_map(|(en, zh)| summary.strip_suffix(en).map(|s| (s, zh)))
        .unwrap_or((summary, " 存在配置问题"));
        return Cow::Owned(format!(
            "{lead}{target}{impact}；运行 herdr config check 查看详情"
        ));
    }
    for (en, zh) in [
        (
            "failed to update release notes status: ",
            "无法保存更新说明的阅读状态：",
        ),
        (
            "failed to update announcement status: ",
            "无法保存公告的阅读状态：",
        ),
    ] {
        if let Some(detail) = payload.strip_prefix(en) {
            return Cow::Owned(format!("{lead}{zh}{detail}"));
        }
    }
    if !lead.is_empty() {
        return Cow::Owned(format!("{lead}{payload}"));
    }
    Cow::Borrowed(line)
}

pub(crate) fn render_config_diagnostic_buffer(
    buffer: &mut Buffer,
    area: Rect,
    message: &str,
    palette: &Palette,
    mut covered: impl FnMut(Rect),
) -> u16 {
    let style = Style::default()
        .fg(palette.fill_foreground())
        .bg(palette.yellow)
        .add_modifier(Modifier::BOLD);
    let mut rendered_rows = 0u16;

    for (row, line) in message
        .lines()
        .filter(|line| !line.trim().is_empty())
        .take(area.height as usize)
        .enumerate()
    {
        let line = diagnostic_text(line, crate::i18n::is_zh());
        let text = format!(" {line} ");
        let width = super::text::display_width(&text).min(usize::from(area.width)) as u16;
        let diagnostic_area = Rect::new(
            area.x + area.width.saturating_sub(width),
            area.y + row as u16,
            width,
            1,
        );

        covered(diagnostic_area);
        Clear.render(diagnostic_area, buffer);
        Paragraph::new(Span::styled(text, style)).render(diagnostic_area, buffer);
        rendered_rows = rendered_rows.saturating_add(1);
    }

    rendered_rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_uses_display_locale_without_changing_snapshot_or_command() {
        let snapshot = "client + endpoint: my-config.toml unreadable; keeping current config; herdr config check";
        assert_eq!(diagnostic_text(snapshot, false), snapshot);
        assert_eq!(diagnostic_text(snapshot, true), "客户端和端点：my-config.toml 无法读取，已保留当前配置；运行 herdr config check 查看详情");
        assert_eq!(
            diagnostic_text("opaque diagnostic", true),
            "opaque diagnostic"
        );
    }

    #[test]
    fn config_diagnostic_uses_non_accent_fill_foreground() {
        let mut palette = Palette::terminal_dark();
        palette.accent_fg = Some(ratatui::style::Color::White);
        assert_ne!(palette.accent_foreground(), palette.fill_foreground());
        let area = Rect::new(0, 0, 40, 1);
        let mut buffer = Buffer::empty(area);
        let mut diagnostic = Rect::default();
        render_config_diagnostic_buffer(&mut buffer, area, "invalid config", &palette, |rect| {
            diagnostic = rect;
        });
        let cell = &buffer[(diagnostic.x + 2, diagnostic.y)];
        assert_eq!(cell.bg, palette.yellow);
        assert_eq!(cell.fg, palette.fill_foreground());
    }

    #[test]
    fn chinese_toasts_use_terminal_cells_instead_of_utf8_bytes() {
        let area = Rect::new(0, 0, 50, 4);
        let feedback = CopyFeedback {
            message: "已复制".into(),
        };
        assert_eq!(
            copy_feedback_rect(area, &feedback, 0, ToastClipboardPosition::TopRight).width,
            10
        );
        let mut buffer = Buffer::empty(area);
        let mut rect = Rect::default();
        render_config_diagnostic_buffer(
            &mut buffer,
            area,
            "配置错误",
            &Palette::terminal_dark(),
            |r| rect = r,
        );
        assert_eq!((rect.x, rect.width), (40, 10));
    }

    #[test]
    fn copy_feedback_rect_uses_configured_position() {
        let area = Rect::new(10, 20, 100, 40);
        let feedback = CopyFeedback {
            message: "copied to clipboard".to_owned(),
        };

        let top = copy_feedback_rect(area, &feedback, 0, ToastClipboardPosition::TopCenter);
        assert_eq!(top.y, area.y);
        assert_eq!(top.x, area.x + area.width.saturating_sub(top.width) / 2);

        let bottom = copy_feedback_rect(area, &feedback, 0, ToastClipboardPosition::BottomCenter);
        assert_eq!(bottom.bottom(), area.bottom());
        assert_eq!(
            bottom.x,
            area.x + area.width.saturating_sub(bottom.width) / 2
        );
    }
}
