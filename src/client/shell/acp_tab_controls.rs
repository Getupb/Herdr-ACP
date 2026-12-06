use super::*;
use crate::i18n::tr;
use crossterm::event::{KeyEventKind, MouseButton, MouseEvent, MouseEventKind};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use unicode_width::UnicodeWidthChar;

#[derive(Clone, Debug)]
pub(super) struct AcpPromptTarget {
    pane: String,
    tab: String,
    boot: String,
    socket: String,
}

#[derive(Debug, Deserialize)]
struct Choice {
    value: String,
    name: String,
}

#[derive(Debug, Deserialize)]
struct OptionRow {
    id: String,
    name: String,
    category: String,
    current: Option<String>,
    choices: Vec<Choice>,
}

#[derive(Debug, Deserialize)]
pub(super) struct TabOptions {
    adapter: String,
    generation: String,
    options: Vec<OptionRow>,
}

#[derive(Debug)]
pub(super) struct ClientAcpTabControls {
    target: AcpPromptTarget,
    pub(super) anchor: Rect,
    pub(super) selected: usize,
    choices: Option<TabOptions>,
    pub(super) loading: Option<Receiver<Result<TabOptions, String>>>,
    applying: bool,
    pub(super) feedback: Option<String>,
}

impl ClientAcpTabControls {
    pub(super) fn rows(&self) -> impl Iterator<Item = (String, bool)> + '_ {
        self.choices
            .iter()
            .flat_map(|options| &options.options)
            .flat_map(|row| {
                let group = match row.category.as_str() {
                    "model" => tr("Model", "\u{6a21}\u{578b}"),
                    "thought_level" => tr("Effort", "\u{63a8}\u{7406}\u{529b}\u{5ea6}"),
                    _ => row.name.as_str(),
                };
                row.choices.iter().map(move |choice| {
                    (
                        format!("{group}: {}", clean_text(&choice.name)),
                        row.current.as_deref() == Some(choice.value.as_str()),
                    )
                })
            })
    }

    pub(super) fn summary(&self) -> Option<String> {
        let result = self.choices.as_ref()?;
        let mut items = vec![clean_text(&result.adapter)];
        for (category, label) in [
            ("model", tr("Model", "\u{6a21}\u{578b}")),
            (
                "thought_level",
                tr("Effort", "\u{63a8}\u{7406}\u{529b}\u{5ea6}"),
            ),
        ] {
            if let Some(row) = result.options.iter().find(|row| row.category == category) {
                if let Some(value) = row.current.as_ref() {
                    let shown = row
                        .choices
                        .iter()
                        .find(|c| c.value == *value)
                        .map_or(value.as_str(), |c| c.name.as_str());
                    items.push(format!("{label}: {}", clean_text(shown)));
                }
            }
        }
        Some(items.join("  \u{00b7}  "))
    }

    pub(super) fn has_effort(&self) -> bool {
        self.choices.as_ref().is_some_and(|result| {
            result
                .options
                .iter()
                .any(|row| row.category == "thought_level")
        })
    }

    fn choice_count(&self) -> usize {
        self.choices
            .as_ref()
            .map_or(0, |r| r.options.iter().map(|o| o.choices.len()).sum())
    }
}

fn clean_text(value: &str) -> String {
    value
        .chars()
        .filter(|ch| {
            !ch.is_control() && !matches!(ch, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(150)
        .collect()
}

pub(super) fn helper_path() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("HERDR_ACP_SETTINGS_HELPER")?);
    (path.is_absolute() && path.is_file()).then_some(path)
}

pub(super) fn descriptor_path(
    helper: &std::path::Path,
    socket: &str,
    pane: &str,
) -> Option<PathBuf> {
    let root = helper.parent()?.parent()?.parent()?;
    let socket = if cfg!(windows) {
        socket.replace('/', "\\").to_lowercase()
    } else {
        socket.to_owned()
    };
    let key = Sha256::digest(format!("{socket}\0{pane}"));
    Some(
        root.join(".local-herdr-config")
            .join("tab-controls")
            .join(format!("{key:x}.json")),
    )
}

fn launch_request(
    target: &AcpPromptTarget,
    change: Option<(String, String, String)>,
) -> Result<TabOptions, String> {
    let helper = helper_path().ok_or_else(|| {
        tr(
            "The ACP settings helper is unavailable.",
            "ACP \u{8bbe}\u{7f6e}\u{7a0b}\u{5e8f}\u{4e0d}\u{53ef}\u{7528}\u{3002}",
        )
        .to_owned()
    })?;
    let mut command = std::process::Command::new("node");
    command.arg(helper);
    if let Some((generation, option, value)) = change {
        command.args([
            "tab-option",
            &target.pane,
            &target.socket,
            &generation,
            &option,
            &value,
        ]);
    } else {
        command.args(["tab-options", &target.pane, &target.socket]);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let output = command.output().map_err(|_| {
        tr(
            "Could not open ACP model controls.",
            "\u{65e0}\u{6cd5}\u{6253}\u{5f00} ACP \u{6a21}\u{578b}\u{8bbe}\u{7f6e}\u{3002}",
        )
        .to_owned()
    })?;
    if let Ok(result) = serde_json::from_slice::<TabOptions>(&output.stdout) {
        if output.status.success() {
            return Ok(result);
        }
    }
    let reason = serde_json::from_slice::<serde_json::Value>(&output.stdout)
        .ok()
        .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(clean_text));
    Err(reason.unwrap_or_else(|| tr("The ACP tab did not return any controls.", "\u{5f53}\u{524d} ACP \u{6807}\u{7b7e}\u{9875}\u{6ca1}\u{6709}\u{8fd4}\u{56de}\u{8bbe}\u{7f6e}\u{9009}\u{9879}\u{3002}").into()))
}

fn start_request(
    target: AcpPromptTarget,
    change: Option<(String, String, String)>,
) -> Option<Receiver<Result<TabOptions, String>>> {
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new()
        .name("herdr-acp-tab-options".into())
        .spawn(move || {
            let _ = send.send(launch_request(&target, change));
        })
        .ok()?;
    Some(receive)
}

fn match_prompt(frame: &FrameData, inner: Rect) -> Option<Rect> {
    const LABELS: [&str; 6] = [
        "[Model]",
        "[模型]",
        "[ Effort / Model ]",
        "[ 推理强度 / 模型 ]",
        "[ Model/effort ]",
        "[ 模型/推理 ]",
    ];
    let cursor = frame
        .cursor
        .as_ref()
        .filter(|c| c.visible && contains(inner, (c.x, c.y)));
    // Readline can wrap the draft. Some Windows hosts temporarily omit the
    // caret from a surface update; the authenticated, live pane can still
    // expose its last rendered prompt at the bottom of its visible viewport.
    if inner.is_empty() {
        return None;
    }
    let bottom = cursor.map_or(inner.bottom().saturating_sub(1), |c| c.y);
    let first = cursor.map_or(inner.y, |c| c.y.saturating_sub(8).max(inner.y));
    for y in (first..=bottom).rev() {
        for label in LABELS {
            let width = UnicodeWidthStr::width(label) as u16;
            if width.saturating_add(3) > inner.width
                || cursor.is_some_and(|c| y == c.y && c.x < inner.x + width + 2)
            {
                continue;
            }
            let mut x = inner.x;
            let matches = label.chars().all(|ch| {
                let index = usize::from(y) * usize::from(frame.width) + usize::from(x);
                x += ch.width().unwrap_or(1) as u16;
                frame
                    .cells
                    .get(index)
                    .is_some_and(|c| c.symbol.starts_with(ch))
            });
            if matches {
                return Some(Rect::new(inner.x, y, width, 1));
            }
        }
    }
    None
}

fn badge_background(frame: &FrameData, badge: Rect) -> Option<u32> {
    if badge.right() >= frame.width || badge.y >= frame.height {
        return None;
    }
    let base = usize::from(badge.y) * usize::from(frame.width);
    frame
        .cells
        .get(base + usize::from(badge.right()))
        .map(|cell| cell.bg)
}

fn style_badge_cells(cells: &mut [crate::protocol::CellData], palette: &Palette, background: u32) {
    let accent = crate::protocol::color_to_u32(palette.accent);
    let flags = crate::protocol::modifier_to_u16(Modifier::BOLD | Modifier::REVERSED);
    for cell in cells {
        cell.fg = accent;
        cell.bg = background;
        cell.modifier &= !flags;
    }
}

pub(super) fn style_model_badge(frame: &mut FrameData, badge: Rect, palette: &Palette) {
    let Some(background) = badge_background(frame, badge) else {
        return;
    };
    let base = usize::from(badge.y) * usize::from(frame.width);
    if let Some(cells) = frame
        .cells
        .get_mut(base + usize::from(badge.x)..base + usize::from(badge.right()))
    {
        style_badge_cells(cells, palette, background);
        // Keep model text in one contiguous write on a legacy Windows console.
        // Seeking between the two double-width glyphs can leave half of an old
        // glyph painted when the pane moves horizontally. Only coalesce this
        // known label; leave the source pane, hit rectangle and cursor intact.
        if cells.len() == 6
            && cells[0].symbol == "["
            && cells[1].symbol == "\u{6a21}"
            && cells[3].symbol == "\u{578b}"
            && cells[5].symbol == "]"
        {
            cells[0].symbol = "[\u{6a21}\u{578b}]".into();
            cells[0].skip = false;
            for trailing in &mut cells[1..] {
                trailing.symbol.clear();
                trailing.skip = true;
                trailing.hyperlink = None;
            }
        }
    }
}

impl ClientShellState {
    pub(super) fn acp_prompt_hit(
        &self,
        frame: &FrameData,
        origin: (u16, u16),
    ) -> Option<(Rect, AcpPromptTarget)> {
        if !self.config.mouse_capture
            || !self.active_endpoint_id.is_local()
            || self.mode != ClientShellMode::Terminal
            || self.overlay.is_some()
        {
            return None;
        }
        let Some(snapshot) = self.snapshot.as_ref() else {
            return None;
        };
        let (Some(pane), Some(tab)) = (
            snapshot.focused_pane_id.as_ref(),
            snapshot.focused_tab_id.as_ref(),
        ) else {
            return None;
        };
        let Some(pane_rect) = self
            .hits
            .panes
            .iter()
            .find(|hit| {
                &hit.pane_id == pane
                    && !hit.popup
                    && hit.scroll.is_none_or(|s| s.offset_from_bottom == 0)
            })
            .map(|h| h.inner_rect)
        else {
            return None;
        };
        let pane_relative = Rect::new(
            pane_rect.x.checked_sub(origin.0)?,
            pane_rect.y.checked_sub(origin.1)?,
            pane_rect.width,
            pane_rect.height,
        );
        let rect = match_prompt(frame, pane_relative)?;
        let rect = Rect::new(
            rect.x + origin.0,
            rect.y + origin.1,
            rect.width,
            rect.height,
        );
        let Some(helper) = helper_path() else {
            return None;
        };
        let socket = crate::api::socket_path().to_string_lossy().into_owned();
        let Some(path) = descriptor_path(&helper, &socket, pane) else {
            return None;
        };
        if path
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_file() && m.len() <= 512)
        {
            Some((
                rect,
                AcpPromptTarget {
                    pane: pane.clone(),
                    tab: tab.clone(),
                    boot: snapshot.boot_id.clone(),
                    socket,
                },
            ))
        } else {
            None
        }
    }

    fn valid_tab_target(&self, target: &AcpPromptTarget) -> bool {
        self.active_endpoint_id.is_local()
            && self.snapshot.as_ref().is_some_and(|s| {
                s.boot_id == target.boot
                    && s.focused_pane_id.as_deref() == Some(target.pane.as_str())
                    && s.focused_tab_id.as_deref() == Some(target.tab.as_str())
            })
    }

    pub(super) fn open_acp_prompt(
        &mut self,
        mouse: MouseEvent,
        outcome: &mut ClientShellInput,
    ) -> bool {
        if self.overlay.is_some()
            || mouse.kind != MouseEventKind::Down(MouseButton::Left)
            || !mouse.modifiers.is_empty()
        {
            return false;
        }
        let Some((anchor, target)) = self.hits.acp_prompt.clone() else {
            return false;
        };
        if !contains(anchor, (mouse.column, mouse.row)) || !self.valid_tab_target(&target) {
            return false;
        }
        let loading = start_request(target.clone(), None);
        let feedback = loading.is_none().then(|| {
            tr(
                "Could not open ACP model controls.",
                "\u{65e0}\u{6cd5}\u{6253}\u{5f00} ACP \u{6a21}\u{578b}\u{8bbe}\u{7f6e}\u{3002}",
            )
            .into()
        });
        self.overlay = Some(ClientShellOverlay::AcpTabControls(ClientAcpTabControls {
            target,
            anchor,
            selected: 0,
            choices: None,
            loading,
            applying: false,
            feedback,
        }));
        self.chrome_drag = None;
        outcome.repaint = true;
        true
    }

    pub(crate) fn tick_acp_tab_controls(&mut self) -> bool {
        let Some(ClientShellOverlay::AcpTabControls(panel)) = self.overlay.as_ref() else {
            return false;
        };
        if !self.valid_tab_target(&panel.target) {
            self.overlay = None;
            return true;
        }
        let Some(ClientShellOverlay::AcpTabControls(panel)) = self.overlay.as_mut() else {
            return false;
        };
        let Some(loading) = panel.loading.as_ref() else {
            return false;
        };
        let result = match loading.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err(tr(
                "The ACP tab did not respond.",
                "ACP \u{6807}\u{7b7e}\u{9875}\u{672a}\u{54cd}\u{5e94}\u{3002}",
            )
            .into()),
        };
        panel.loading = None;
        match result {
            Ok(result) => {
                panel.feedback = panel.applying.then(|| {
                    tr(
                        "Updated this tab only.",
                        "\u{5df2}\u{66f4}\u{65b0}\u{5f53}\u{524d}\u{6807}\u{7b7e}\u{9875}\u{3002}",
                    )
                    .into()
                });
                panel.choices = Some(result);
                panel.selected = panel.selected.min(panel.choice_count().saturating_sub(1));
            }
            Err(error) => panel.feedback = Some(error),
        }
        panel.applying = false;
        true
    }

    fn select_acp_option(&mut self, index: usize, outcome: &mut ClientShellInput) {
        let Some(ClientShellOverlay::AcpTabControls(panel)) = self.overlay.as_ref() else {
            return;
        };
        if !self.valid_tab_target(&panel.target) || panel.loading.is_some() {
            return;
        }
        let Some(ClientShellOverlay::AcpTabControls(panel)) = self.overlay.as_mut() else {
            return;
        };
        let Some(cached) = panel.choices.as_ref() else {
            return;
        };
        let Some((option, choice)) = cached
            .options
            .iter()
            .flat_map(|o| o.choices.iter().map(move |c| (o, c)))
            .nth(index)
        else {
            return;
        };
        panel.selected = index;
        if option.current.as_deref() == Some(choice.value.as_str()) {
            outcome.repaint = true;
            return;
        }
        panel.loading = start_request(
            panel.target.clone(),
            Some((
                cached.generation.clone(),
                option.id.clone(),
                choice.value.clone(),
            )),
        );
        panel.applying = panel.loading.is_some();
        panel.feedback = panel.loading.is_none().then(|| {
            tr(
                "Could not update this tab.",
                "\u{65e0}\u{6cd5}\u{66f4}\u{65b0}\u{5f53}\u{524d}\u{6807}\u{7b7e}\u{9875}\u{3002}",
            )
            .into()
        });
        outcome.repaint = true;
    }

    pub(super) fn route_acp_controls_key(
        &mut self,
        key: &crate::input::TerminalKey,
        outcome: &mut ClientShellInput,
    ) -> bool {
        let Some(ClientShellOverlay::AcpTabControls(panel)) = self.overlay.as_mut() else {
            return false;
        };
        if !key.modifiers.is_empty() || key.kind == KeyEventKind::Release {
            return true;
        }
        match key.code {
            KeyCode::Esc => {
                self.overlay = None;
                outcome.repaint = true;
            }
            KeyCode::Enter if key.kind == KeyEventKind::Press => {
                let i = panel.selected;
                self.select_acp_option(i, outcome);
            }
            KeyCode::Up | KeyCode::PageUp => {
                panel.selected = panel
                    .selected
                    .saturating_sub(if key.code == KeyCode::PageUp { 8 } else { 1 });
                outcome.repaint = true;
            }
            KeyCode::Down | KeyCode::Tab | KeyCode::PageDown => {
                panel.selected = (panel.selected
                    + if key.code == KeyCode::PageDown { 8 } else { 1 })
                .min(panel.choice_count().saturating_sub(1));
                outcome.repaint = true;
            }
            _ => {}
        }
        true
    }

    pub(super) fn route_acp_controls_mouse(
        &mut self,
        mouse: MouseEvent,
        outcome: &mut ClientShellInput,
    ) -> bool {
        let Some(ClientShellOverlay::AcpTabControls(panel)) = self.overlay.as_mut() else {
            return false;
        };
        let point = (mouse.column, mouse.row);
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some((_, index)) = self
                    .hits
                    .acp_control_rows
                    .iter()
                    .copied()
                    .find(|(r, _)| contains(*r, point))
                {
                    self.select_acp_option(index, outcome);
                } else if contains(self.hits.overlay_cancel, point)
                    || !contains(self.hits.acp_controls_area, point)
                {
                    self.overlay = None;
                    outcome.repaint = true;
                }
            }
            MouseEventKind::ScrollUp => {
                panel.selected = panel.selected.saturating_sub(1);
                outcome.repaint = true;
            }
            MouseEventKind::ScrollDown => {
                panel.selected = (panel.selected + 1).min(panel.choice_count().saturating_sub(1));
                outcome.repaint = true;
            }
            _ => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::CursorState;

    fn frame(badge: &str, wrapped: bool) -> FrameData {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 70, 15));
        buffer.set_string(4, 9, badge, Style::default());
        FrameData::from_ratatui_buffer_with_hyperlinks(
            &buffer,
            Some(CursorState {
                x: 27,
                y: if wrapped { 10 } else { 9 },
                visible: true,
                shape: 0,
            }),
            &[],
        )
    }

    #[test]
    fn badge_is_detected_only_at_the_focused_input_edge() {
        let inner = Rect::new(4, 2, 60, 12);
        let mut current = frame("[模型]", false);
        assert_eq!(match_prompt(&current, inner), Some(Rect::new(4, 9, 6, 1)));
        current.cursor = None;
        assert_eq!(match_prompt(&current, inner), Some(Rect::new(4, 9, 6, 1)));
        let en = frame("[ Model/effort ]", false);
        assert_eq!(match_prompt(&en, inner), Some(Rect::new(4, 9, 16, 1)));
        let zh = frame("[ \u{6a21}\u{578b}/\u{63a8}\u{7406} ]", true);
        assert_eq!(match_prompt(&zh, inner), Some(Rect::new(4, 9, 13, 1)));
        assert!(match_prompt(&en, Rect::new(5, 2, 60, 12)).is_none());
        assert!(match_prompt(&frame("[ Model/effort??]", false), inner).is_none());
    }

    #[test]
    fn model_badge_keeps_the_same_glyph_width_and_normal_background_at_either_sidebar_width() {
        use ratatui::style::Color;
        let p = Palette::terminal_dark();
        let mut encoder = crate::protocol::render_ansi::BlitEncoder::default();
        for x in [26, 4, 0, 26] {
            let y = 2;
            let mut buffer = Buffer::empty(Rect::new(0, 0, 60, 5));
            buffer.set_string(
                x,
                y,
                "[\u{6a21}\u{578b}]",
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::White)
                    .add_modifier(Modifier::BOLD | Modifier::REVERSED),
            );
            buffer.set_string(
                x + 6,
                y,
                "  codex-acp > ",
                Style::default().bg(Color::Black),
            );
            let mut frame = FrameData::from_ratatui_buffer(&buffer, None);
            let badge = Rect::new(x, y, 6, 1);
            let start = usize::from(y) * 60 + usize::from(x);
            let saved = frame.cells[start..start + 7].to_vec();
            assert_eq!(match_prompt(&frame, Rect::new(x, y, 30, 1)), Some(badge));
            style_model_badge(&mut frame, badge, &p);
            let result = &frame.cells[start..start + 7];
            assert_eq!(result[0].symbol, "[\u{6a21}\u{578b}]");
            assert_eq!(result[0].symbol.width(), usize::from(badge.width));
            assert!(!result[0].skip);
            assert!(result[1..6].iter().all(|c| c.skip && c.symbol.is_empty()));
            for c in &result[..6] {
                assert_eq!(c.bg, result[6].bg);
                assert_eq!(c.fg, crate::protocol::color_to_u32(p.accent));
                assert_eq!(c.modifier, 0);
            }
            assert_eq!(result[6], saved[6]);
            let painted = encoder.encode(&frame, false);
            let out = String::from_utf8_lossy(&painted.bytes);
            assert_eq!(out.matches("[\u{6a21}\u{578b}]").count(), 1, "{out:?}");
            encoder.commit(frame, painted);
        }
    }

    #[test]
    fn clicking_the_current_acp_badge_opens_native_controls_without_typing() {
        let mut state = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
        let snapshot = super::super::tests::snapshot();
        let area = Rect::new(4, 9, 13, 1);
        let target = AcpPromptTarget {
            pane: snapshot.focused_pane_id.clone().unwrap(),
            tab: snapshot.focused_tab_id.clone().unwrap(),
            boot: snapshot.boot_id.clone(),
            socket: "isolated-missing-test-socket".into(),
        };
        state.set_snapshot(Box::new(snapshot));
        state.hits.acp_prompt = Some((area, target));
        let mut outcome = ClientShellInput::default();
        state.handle_mouse(
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: area.x,
                row: area.y,
                modifiers: crossterm::event::KeyModifiers::NONE,
            },
            &mut outcome,
        );
        assert!(matches!(
            state.overlay,
            Some(ClientShellOverlay::AcpTabControls(_))
        ));
        assert!(outcome.repaint);
        assert!(outcome.actions.is_empty());
    }
}
