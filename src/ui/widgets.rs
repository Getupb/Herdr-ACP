use crate::app::state::Palette;
use ratatui::{buffer::Buffer, style::Style};
use unicode_width::UnicodeWidthStr;

use ratatui::layout::{Constraint, Layout, Rect};

pub(crate) fn centered_popup_rect(area: Rect, popup_width: u16, popup_height: u16) -> Option<Rect> {
    let popup_width = popup_width.min(area.width.saturating_sub(4));
    let popup_height = popup_height.min(area.height.saturating_sub(2));
    if popup_width < 4 || popup_height < 4 {
        return None;
    }

    Some(Rect::new(
        area.x + area.width.saturating_sub(popup_width) / 2,
        area.y + area.height.saturating_sub(popup_height) / 2,
        popup_width,
        popup_height,
    ))
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ModalStackAreas {
    pub header: Rect,
    pub content: Rect,
    pub footer: Option<Rect>,
    pub actions: Option<Rect>,
}

pub(crate) fn modal_stack_areas(
    inner: Rect,
    header_height: u16,
    footer_height: u16,
    actions_height: u16,
    gap: u16,
) -> ModalStackAreas {
    #[derive(Clone, Copy)]
    enum Slot {
        Header,
        Content,
        Footer,
        Actions,
    }

    let mut constraints = Vec::new();
    let mut slots = Vec::new();
    let mut push = |slot: Slot, constraint: Constraint| {
        if !slots.is_empty() {
            constraints.push(Constraint::Length(gap));
        }
        constraints.push(constraint);
        slots.push(slot);
    };

    push(Slot::Header, Constraint::Length(header_height));
    push(Slot::Content, Constraint::Min(0));
    if footer_height > 0 {
        push(Slot::Footer, Constraint::Length(footer_height));
    }
    if actions_height > 0 {
        push(Slot::Actions, Constraint::Length(actions_height));
    }

    let areas = Layout::vertical(constraints).split(inner);
    let mut result = ModalStackAreas {
        header: Rect::default(),
        content: Rect::default(),
        footer: None,
        actions: None,
    };
    for (slot, area) in slots.into_iter().zip(areas.iter().step_by(2).copied()) {
        match slot {
            Slot::Header => result.header = area,
            Slot::Content => result.content = area,
            Slot::Footer => result.footer = Some(area),
            Slot::Actions => result.actions = Some(area),
        }
    }
    result
}

fn action_button_width(hint: Option<&str>, label: &str) -> u16 {
    let hint_width = hint.map_or(0, |s| super::text::display_width(s) + 1);
    (2 + hint_width + super::text::display_width(label))
        .try_into()
        .unwrap_or(u16::MAX)
}

pub(crate) fn close_button_rect(area: Rect) -> Rect {
    let width = action_button_width(Some("esc"), crate::i18n::tr("close", "关闭")).min(area.width);
    Rect::new(area.x + area.width.saturating_sub(width), area.y, width, 1)
}

pub(crate) fn continue_button_rect(area: Rect) -> Rect {
    Rect::new(
        area.x,
        area.y,
        action_button_width(Some("↵"), crate::i18n::tr("continue", "继续")).min(area.width),
        1,
    )
}

/// Shared palette for opaque client chrome, independent of terminal content.
pub(crate) fn chrome_modal_palette(base: &Palette) -> Palette {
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

pub(crate) fn chrome_card(b: &mut Buffer, a: Rect, bg: ratatui::style::Color) -> Option<Rect> {
    let inner = panel_inner(a)?;
    clear_panel(b, a, bg);
    Some(inner)
}

fn panel_inner(a: Rect) -> Option<Rect> {
    (a.width >= 2 && a.height >= 2).then(|| Rect::new(a.x + 1, a.y + 1, a.width - 2, a.height - 2))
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
mod tests {
    use super::*;

    #[test]
    fn button_hitbox_matches_chinese_terminal_cells() {
        assert_eq!(action_button_width(Some("esc"), "关闭"), 10);
        assert_eq!(action_button_width(None, "继续"), 6);
        assert_eq!(action_button_width(Some("esc"), "close"), 11);
    }
}
