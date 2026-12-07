//! Settings for the local ACP communication policy. Edits and proposals remain
//! in the overlay until explicitly saved.
use super::*;
use crate::i18n::tr;
use crossterm::event::{KeyCode, KeyEventKind, KeyModifiers};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Policy {
    blocked: Vec<String>,
    fallbacks: BTreeMap<String, Vec<String>>,
    agents: BTreeMap<String, Persona>,
    rules: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Persona {
    identity: String,
    memory: String,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Page {
    #[default]
    Block,
    Fallback,
    Memory,
    Rules,
}

impl Page {
    const ALL: [Self; 4] = [Self::Block, Self::Fallback, Self::Memory, Self::Rules];
    fn label(self) -> &'static str {
        match self {
            Self::Block => tr("Block", "阻断"),
            Self::Fallback => tr("Fallback", "接替"),
            Self::Memory => tr("Memory", "记忆"),
            Self::Rules => tr("Rules", "规则"),
        }
    }
    fn description(self) -> &'static str {
        match self {
            Self::Block => tr(
                "Block sending to AND receiving from the selected ACP.",
                "所选 ACP 不能向团队发送消息，也不能接收团队消息。",
            ),
            Self::Fallback => tr(
                "Choose connected and signed-in agents in fallback order.",
                "从已接入且已登录的智能体中，按顺序选择接替者。",
            ),
            Self::Memory => tr(
                "Set identity and memory for a signed-in agent.",
                "为已登录的智能体设置身份与记忆。",
            ),
            Self::Rules => tr(
                "Rules supplied when agents communicate.",
                "设置智能体在团队通信时遵循的提示词。",
            ),
        }
    }
    fn has_agents(self) -> bool {
        matches!(self, Self::Block | Self::Fallback | Self::Memory)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Action {
    Page(usize),
    Agent(usize),
    Toggle,
    Pick(usize),
    Edit,
    EditMemory,
    Save,
    Reload,
}

#[derive(Debug)]
enum Field {
    Identity(String),
    Memory(String),
    Rules,
}

#[derive(Debug)]
struct Edit {
    field: Field,
    editor: TextEditor,
    original: String,
}

#[derive(Debug)]
struct FallbackPicker {
    id: String,
    choices: Vec<String>,
    order: Vec<String>,
    original: Vec<String>,
    selected: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Operation {
    Load,
    Save,
}
#[derive(Debug)]
struct Pending {
    op: Operation,
    response: Receiver<Result<NativeAcpSettings, String>>,
}

#[derive(Debug, Default)]
pub(super) struct Settings {
    draft: Policy,
    saved: Policy,
    pub(super) page: Page,
    signed_in: BTreeMap<String, String>,
    connected: BTreeMap<String, String>,
    picker: Option<FallbackPicker>,
    lead: Option<String>,
    selected: usize,
    loaded: bool,
    pending: Option<Pending>,
    edit: Option<Edit>,
    message: Option<String>,
}

impl Settings {
    pub(super) fn exclusive(&self) -> bool {
        self.pending.is_some() || self.edit.is_some() || self.picker.is_some()
    }

    fn ids(&self) -> Vec<&str> {
        if matches!(self.page, Page::Block | Page::Fallback) {
            return self.connected.keys().map(String::as_str).collect();
        }
        if self.page == Page::Memory {
            return self.signed_in.keys().map(String::as_str).collect();
        }
        Vec::new()
    }

    fn footer_buttons(&self) -> Vec<FooterButton> {
        if self.pending.is_some() {
            return Vec::new();
        }
        if self.picker.is_some() {
            return vec![
                (tr(" Space Select ", " Space 选择 "), Some(Action::Toggle)),
                (tr(" Enter Apply ", " Enter 应用 "), Some(Action::Save)),
                (tr(" Esc Cancel ", " Esc 取消 "), None),
            ];
        }
        if self.edit.is_some() {
            return vec![
                (tr(" Enter Draft ", " Enter 留在草稿 "), Some(Action::Save)),
                (tr(" Esc Cancel ", " Esc 取消 "), None),
            ];
        }
        if !self.loaded {
            return vec![
                (tr(" R Retry ", " R 重试 "), Some(Action::Reload)),
                (tr(" Esc Close ", " Esc 关闭 "), None),
            ];
        }
        let mut buttons = Vec::new();
        if self.page.has_agents() && !self.ids().is_empty() {
            match self.page {
                Page::Block => buttons.push((
                    tr(" Space Toggle ", " Space 切换阻断 "),
                    Some(Action::Toggle),
                )),
                Page::Fallback => {
                    buttons.push((tr(" E Edit fallbacks ", " E 编辑接替 "), Some(Action::Edit)))
                }
                Page::Memory => {
                    buttons.push((tr(" E Identity ", " E 编辑身份 "), Some(Action::Edit)));
                    buttons.push((tr(" M Memory ", " M 编辑记忆 "), Some(Action::EditMemory)));
                }
                _ => {}
            }
        } else if !self.page.has_agents() {
            buttons.push((tr(" E Edit ", " E 编辑 "), Some(Action::Edit)));
        }
        buttons.extend([
            (tr(" Enter Save ", " Enter 保存 "), Some(Action::Save)),
            (tr(" Esc Close ", " Esc 关闭 "), None),
        ]);
        buttons
    }

    pub(super) fn footer_height(&self, width: u16) -> u16 {
        footer_cells(width, self.footer_buttons())
            .last()
            .map_or(0, |(row, _, _, _, _)| row + 1)
    }

    fn selected_id(&self) -> Option<String> {
        self.ids().get(self.selected).map(|id| (*id).to_owned())
    }

    fn start(&mut self, op: Operation, argument: Option<String>) {
        if self.pending.is_some() {
            return;
        }
        let (send, response) = mpsc::channel();
        let started = std::thread::Builder::new()
            .name("herdr-communication-settings".into())
            .spawn(move || {
                let result = match op {
                    Operation::Load => super::settings::native_acp_settings(&["comm-list"]),
                    Operation::Save => super::settings::native_acp_settings_with_input(
                        &["comm-save"],
                        argument.as_deref(),
                    ),
                };
                let _ = send.send(result);
            });
        match started {
            Ok(_) => {
                self.pending = Some(Pending { op, response });
                self.message = None;
            }
            Err(_) => {
                self.message = Some(
                    tr(
                        "Could not start communication settings.",
                        "无法启动通信设置。",
                    )
                    .into(),
                )
            }
        }
    }

    fn tick(&mut self) -> bool {
        let Some(pending) = &self.pending else {
            return false;
        };
        let result = match pending.response.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                Err(tr("The communication helper stopped.", "通信设置程序已停止。").into())
            }
        };
        let op = pending.op;
        self.pending = None;
        let result = result.and_then(|response| {
            let policy = response.communication.ok_or_else(|| {
                tr(
                    "The communication helper returned no policy.",
                    "通信设置程序未返回策略。",
                )
                .to_owned()
            })?;
            Ok((policy, response.adapter, response.providers))
        });
        match result {
            Ok((policy, lead, providers)) => {
                let selected = self.selected_id();
                self.lead = lead.filter(|id| !id.is_empty());
                self.signed_in = providers
                    .iter()
                    .filter(|p| super::settings::cli_status(p).0 == "logged-in")
                    .map(|p| (p.id.clone(), p.name.clone()))
                    .collect();
                self.connected = providers
                    .into_iter()
                    .filter(|p| {
                        self.signed_in.contains_key(&p.id) && super::settings::acp_is_ready(p)
                    })
                    .map(|p| (p.id, p.name))
                    .collect();
                if !self.loaded || op == Operation::Save {
                    self.saved = policy.clone();
                    self.draft = policy;
                }
                self.loaded = true;
                self.message = (op == Operation::Save)
                    .then(|| tr("Communication settings saved.", "通信设置已保存。").into());
                self.selected = selected
                    .and_then(|id| self.ids().iter().position(|candidate| *candidate == id))
                    .unwrap_or(0);
            }
            Err(error) => self.message = Some(error),
        }
        true
    }

    fn open_edit(&mut self, field: Field, text: String) {
        let text = escaped(&text);
        self.edit = Some(Edit {
            field,
            editor: TextEditor::new(&text, false),
            original: text,
        });
        self.message = None;
    }

    fn save_edit(&mut self) {
        let Some(edit) = self.edit.take() else {
            return;
        };
        let value = unescape(edit.editor.as_str());
        let maximum = 4000;
        if value.encode_utf16().count() > maximum {
            self.message = Some(format!(
                "{} {maximum}",
                tr("Maximum characters:", "最大字符数：")
            ));
            self.edit = Some(edit);
            return;
        }
        if edit.original == edit.editor.as_str() {
            return;
        }
        match &edit.field {
            Field::Identity(id) | Field::Memory(id) => {
                if !value.is_empty()
                    && !self.draft.agents.contains_key(id)
                    && self.draft.agents.len() >= 32
                {
                    self.message = Some(
                        tr(
                            "At most 32 agents can have an identity or memory.",
                            "最多可为 32 个智能体设置身份或记忆。",
                        )
                        .into(),
                    );
                    self.edit = Some(edit);
                    return;
                }
                let persona = self.draft.agents.entry(id.clone()).or_default();
                if matches!(edit.field, Field::Identity(_)) {
                    persona.identity = value;
                } else {
                    persona.memory = value;
                }
                if persona.identity.is_empty() && persona.memory.is_empty() {
                    self.draft.agents.remove(id);
                }
            }
            Field::Rules => self.draft.rules = value,
        }
        if self.pending.is_none() {
            self.message = Some(
                tr(
                    "Draft updated. Enter saves it.",
                    "草稿已更新。按 Enter 保存。",
                )
                .into(),
            );
        }
    }

    fn open_picker(&mut self, id: String) {
        let choices: Vec<_> = self
            .connected
            .keys()
            .filter(|peer| **peer != id)
            .cloned()
            .collect();
        let order: Vec<_> = self
            .draft
            .fallbacks
            .get(&id)
            .into_iter()
            .flatten()
            .filter(|peer| choices.contains(peer))
            .cloned()
            .collect();
        self.picker = Some(FallbackPicker {
            id,
            choices,
            original: order.clone(),
            order,
            selected: 0,
        });
        self.message = None;
    }

    fn picker_action(&mut self, action: Action) {
        let Some(picker) = self.picker.as_mut() else {
            return;
        };
        if let Action::Agent(index) | Action::Pick(index) = action {
            picker.selected = index.min(picker.choices.len().saturating_sub(1));
        }
        match action {
            Action::Toggle | Action::Pick(_) => {
                let Some(id) = picker.choices.get(picker.selected) else {
                    return;
                };
                if let Some(index) = picker.order.iter().position(|peer| peer == id) {
                    picker.order.remove(index);
                } else if picker.order.len() < 5 {
                    picker.order.push(id.clone());
                } else {
                    self.message =
                        Some(tr("Use at most five replacements.", "最多选择五个接替者。").into());
                    return;
                }
                self.message = None;
            }
            Action::Save => {
                let picker = self.picker.take().unwrap();
                if picker.original == picker.order {
                    return;
                }
                if picker.order.is_empty() {
                    self.draft.fallbacks.remove(&picker.id);
                } else if self.draft.fallbacks.contains_key(&picker.id)
                    || self.draft.fallbacks.len() < 32
                {
                    self.draft.fallbacks.insert(picker.id, picker.order);
                } else {
                    self.picker = Some(picker);
                    self.message = Some(
                        tr(
                            "At most 32 agents can have fallback overrides.",
                            "最多可为 32 个智能体设置接替。",
                        )
                        .into(),
                    );
                    return;
                }
                self.message = Some(
                    tr(
                        "Draft updated. Enter saves it.",
                        "草稿已更新。按 Enter 保存。",
                    )
                    .into(),
                );
            }
            _ => {}
        }
    }

    fn perform(&mut self, action: Action) {
        if self.pending.is_some() {
            return;
        }
        if self.picker.is_some() {
            self.picker_action(action);
            return;
        }
        if self.edit.is_some() {
            match action {
                Action::Save => self.save_edit(),
                _ => {}
            }
            return;
        }
        match action {
            Action::Page(index) => {
                if let Some(page) = Page::ALL.get(index) {
                    self.page = *page;
                    self.selected = self.selected.min(self.ids().len().saturating_sub(1));
                }
            }
            Action::Reload if !self.loaded => self.start(Operation::Load, None),
            _ if !self.loaded => {}
            Action::Agent(index) => {
                self.selected = index.min(self.ids().len().saturating_sub(1));
            }
            Action::Toggle if self.page == Page::Block => {
                if let Some(id) = self.selected_id() {
                    if self.draft.blocked.contains(&id) {
                        self.draft.blocked.retain(|candidate| candidate != &id);
                    } else if self.draft.blocked.len() >= 64 {
                        self.message = Some(
                            tr("At most 64 ACPs can be blocked.", "最多可阻断 64 个 ACP。").into(),
                        );
                        return;
                    } else {
                        self.draft.blocked.push(id.clone());
                        self.draft.blocked.sort_unstable();
                    }
                    self.selected = self
                        .ids()
                        .iter()
                        .position(|candidate| *candidate == id)
                        .unwrap_or(0);
                }
            }
            Action::Edit | Action::EditMemory => {
                let selected = self.selected_id();
                let (field, text) = match self.page {
                    Page::Block => {
                        self.perform(Action::Toggle);
                        return;
                    }
                    Page::Fallback => {
                        let Some(id) = selected else {
                            return;
                        };
                        self.open_picker(id);
                        return;
                    }
                    Page::Memory => {
                        let Some(id) = selected else {
                            return;
                        };
                        let persona = self.draft.agents.get(&id).cloned().unwrap_or_default();
                        if action == Action::EditMemory {
                            (Field::Memory(id), persona.memory)
                        } else {
                            (Field::Identity(id), persona.identity)
                        }
                    }
                    Page::Rules => (Field::Rules, self.draft.rules.clone()),
                };
                self.open_edit(field, text);
            }
            Action::Save => {
                if self.saved == self.draft {
                    self.message = Some(tr("No changes to save.", "没有需要保存的更改。").into());
                    return;
                }
                match serde_json::to_string(&self.draft) {
                    Ok(json) => self.start(Operation::Save, Some(json)),
                    _ => {
                        self.message = Some(
                            tr(
                                "Draft is too large to save. Shorten a field and try again.",
                                "草稿过长，无法保存。请缩短后重试。",
                            )
                            .into(),
                        )
                    }
                }
            }
            _ => {}
        }
    }
}

fn escaped(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\\n")
}

fn unescape(value: &str) -> String {
    let mut result = String::new();
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some('n')) => {
                result.push('\n');
                chars.next();
            }
            ('\\', Some('\\')) => {
                result.push('\\');
                chars.next();
            }
            _ => result.push(c),
        }
    }
    result
}

impl ClientShellState {
    pub(super) fn open_communication_settings(&mut self) {
        if let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() {
            settings.communication.start(Operation::Load, None);
        }
    }

    pub(super) fn tick_communication_settings(&mut self) -> bool {
        match self.overlay.as_mut() {
            Some(ClientShellOverlay::Settings(settings)) => settings.communication.tick(),
            _ => false,
        }
    }

    pub(super) fn handle_communication_action(
        &mut self,
        action: Action,
        outcome: &mut ClientShellInput,
    ) {
        if let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() {
            if settings.section == ClientSettingsSection::Communication {
                settings.communication.perform(action);
                outcome.repaint = true;
            }
        }
    }

    pub(super) fn insert_communication_text(&mut self, text: &str) -> bool {
        let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() else {
            return false;
        };
        if settings.section != ClientSettingsSection::Communication {
            return false;
        }
        let Some(edit) = settings.communication.edit.as_mut() else {
            return false;
        };
        if edit.editor.as_str().len().saturating_add(text.len()) <= 24_000 {
            edit.editor.insert(&escaped(text));
        }
        true
    }

    pub(super) fn cancel_communication_edit(&mut self) -> bool {
        let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() else {
            return false;
        };
        if settings.section != ClientSettingsSection::Communication {
            return false;
        }
        if settings.communication.pending.is_some() {
            return true;
        }
        if settings.communication.edit.take().is_some()
            || settings.communication.picker.take().is_some()
        {
            settings.communication.message = None;
            return true;
        }
        false
    }

    pub(super) fn route_communication_key(
        &mut self,
        key: &crate::input::TerminalKey,
        code: KeyCode,
        modifiers: KeyModifiers,
        outcome: &mut ClientShellInput,
    ) -> bool {
        let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() else {
            return false;
        };
        if settings.section != ClientSettingsSection::Communication {
            return false;
        }
        let comm = &mut settings.communication;
        if key.kind == KeyEventKind::Release || comm.pending.is_some() {
            return true;
        }
        if let Some(picker) = comm.picker.as_ref() {
            let action = match code {
                KeyCode::Esc => {
                    self.cancel_communication_edit();
                    outcome.repaint = true;
                    return true;
                }
                KeyCode::Up => Action::Agent(picker.selected.saturating_sub(1)),
                KeyCode::Down => Action::Agent(picker.selected.saturating_add(1)),
                KeyCode::Char(' ') => Action::Toggle,
                KeyCode::Enter => Action::Save,
                _ => return true,
            };
            comm.picker_action(action);
            outcome.repaint = true;
            return true;
        }
        if let Some(edit) = comm.edit.as_mut() {
            match code {
                KeyCode::Esc => {
                    self.cancel_communication_edit();
                }
                KeyCode::Enter if modifiers.is_empty() => comm.save_edit(),
                _ if edit.editor.as_str().len() < 24_000 || !matches!(code, KeyCode::Char(_)) => {
                    edit.editor.handle_key(key);
                }
                _ => {}
            }
            outcome.repaint = true;
            return true;
        }
        if !modifiers.is_empty() {
            return false;
        }
        let action = match code {
            KeyCode::Char(c @ '1'..='4') => Action::Page((c as u8 - b'1') as usize),
            KeyCode::Up => Action::Agent(comm.selected.saturating_sub(1)),
            KeyCode::Down => Action::Agent(comm.selected.saturating_add(1)),
            KeyCode::Char(' ') => Action::Toggle,
            KeyCode::Char('e') => Action::Edit,
            KeyCode::Char('m') => Action::EditMemory,
            KeyCode::Char('r') => Action::Reload,
            KeyCode::Enter => Action::Save,
            _ => return false,
        };
        comm.perform(action);
        outcome.repaint = true;
        true
    }
}

use crate::protocol::CursorState;

#[derive(Default)]
pub(super) struct View {
    pub(super) actions: Vec<(Rect, AcpUiAction)>,
    pub(super) cancel: Rect,
    pub(super) cursor: Option<CursorState>,
}

fn comm_rect(area: Rect, y: u16) -> Rect {
    if y >= area.bottom() {
        Rect::default()
    } else {
        Rect::new(area.x, y, area.width, 1)
    }
}

fn display(buffer: &mut Buffer, area: Rect, text: &str, style: Style) {
    if !area.is_empty() {
        let safe: String = text
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        super::render::put_text(buffer, area.x, area.y, area.width, &safe, style);
    }
}

type FooterButton = (&'static str, Option<Action>);
type FooterCell = (u16, u16, u16, &'static str, Option<Action>);

/// Plan right-aligned rows from the bottom up to keep Esc in the lower-right.
fn footer_cells(width: u16, buttons: Vec<FooterButton>) -> Vec<FooterCell> {
    let mut cells = Vec::with_capacity(buttons.len());
    let (mut row, mut end) = (0, width);
    for (label, action) in buttons.into_iter().rev() {
        let cells_wide = super::render::display_width(label).min(width);
        if cells_wide == 0 {
            break;
        }
        if end < cells_wide {
            row += 1;
            end = width;
        }
        let start = end - cells_wide;
        cells.push((row, start, cells_wide, label, action));
        end = start.saturating_sub(1);
    }
    cells
}

fn draw_footer_shortcut(buffer: &mut Buffer, area: Rect, label: &str, palette: &Palette) {
    let style = Style::default().fg(palette.text).bg(palette.panel_bg);
    display(buffer, area, label, style);
    if let Some(key) = label.split_whitespace().next() {
        let offset = super::render::display_width(&label[..label.len() - label.trim_start().len()]);
        let key_area = Rect::new(
            area.x + offset,
            area.y,
            super::render::display_width(key).min(area.width.saturating_sub(offset)),
            1,
        );
        display(
            buffer,
            key_area,
            key,
            style.fg(palette.accent).add_modifier(Modifier::BOLD),
        );
    }
}

fn draw_message_preview(buffer: &mut Buffer, area: Rect, start: u16, value: &str, style: Style) {
    use unicode_segmentation::UnicodeSegmentation;
    let mut y = start;
    for line in value.lines() {
        let (mut used, mut from) = (0u16, 0usize);
        for (at, fragment) in line.grapheme_indices(true) {
            let width = super::render::display_width(fragment);
            if used.saturating_add(width) > area.width && used > 0 {
                display(buffer, comm_rect(area, y), &line[from..at], style);
                y += 1;
                from = at;
                used = 0;
                if y >= area.bottom() {
                    return;
                }
            }
            used += width;
        }
        display(buffer, comm_rect(area, y), &line[from..], style);
        y += 1;
        if y >= area.bottom() {
            return;
        }
    }
}

fn cap(buffer: &mut Buffer, area: Rect, label: &str, active: bool, palette: &Palette) {
    let style = if active {
        Style::default()
            .fg(palette.accent_foreground())
            .bg(palette.accent)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(palette.text).bg(palette.panel_bg)
    };
    buffer.set_style(area, style);
    display(buffer, area, label, style);
}

pub(super) fn draw(
    buffer: &mut Buffer,
    area: Rect,
    footer: Rect,
    comm: &Settings,
    palette: &Palette,
) -> View {
    let mut view = View::default();
    let normal = Style::default().fg(palette.text).bg(palette.panel_bg);
    let muted = normal.fg(palette.overlay1);
    let accent = normal.fg(palette.accent);
    let bold = normal.add_modifier(Modifier::BOLD);
    let mut y = area.y;
    let pending = comm.pending.is_some();
    if let Some(picker) = &comm.picker {
        let label = format!("{}: {}", tr("Choose replacements", "选择接替者"), picker.id);
        display(buffer, comm_rect(area, y), &label, bold);
        y += 1;
        display(
            buffer,
            comm_rect(area, y),
            tr(
                "Click or press Space in the order you want. Choose again to remove.",
                "按接替顺序点选或按空格，再选一次可取消。",
            ),
            muted,
        );
        y += 2;
        if let Some(message) = &comm.message {
            display(buffer, comm_rect(area, y), message, accent);
            y += 1;
        }
        if picker.choices.is_empty() {
            display(
                buffer,
                comm_rect(area, y),
                tr("No other eligible agents.", "没有其他可接替的智能体。"),
                muted,
            );
        }
        let rows = area.bottom().saturating_sub(y) as usize;
        let start = picker.selected.saturating_sub(rows.saturating_sub(1));
        for (offset, (index, id)) in picker
            .choices
            .iter()
            .enumerate()
            .skip(start)
            .take(rows)
            .enumerate()
        {
            let row = comm_rect(area, y + offset as u16);
            let number = picker
                .order
                .iter()
                .position(|peer| peer == id)
                .map_or_else(|| " ".to_owned(), |pos| (pos + 1).to_string());
            let name = comm
                .connected
                .get(id)
                .filter(|name| !name.is_empty())
                .unwrap_or(id);
            cap(
                buffer,
                row,
                &format!("  [{number}] {name}"),
                index == picker.selected,
                palette,
            );
            view.actions
                .push((row, AcpUiAction::Communication(Action::Pick(index))));
        }
    } else if let Some(edit) = &comm.edit {
        let label = match &edit.field {
            Field::Identity(_) => tr("Edit identity", "编辑身份"),
            Field::Memory(_) => tr("Edit memory", "编辑记忆"),
            Field::Rules => tr("Edit communication rules", "编辑通信规则"),
        };
        display(buffer, comm_rect(area, y), label, bold);
        y += 1;
        let tip = tr(
            "Enter keeps the edit in your draft. Use \\n for a line break.",
            "按 Enter 将修改保留在草稿中，用 \\n 换行。",
        );
        display(buffer, comm_rect(area, y), tip, muted);
        y += 1;
        if let Field::Identity(id) | Field::Memory(id) = &edit.field {
            display(buffer, comm_rect(area, y), id, muted);
            y += 1;
        }
        if !pending {
            view.cursor = super::text_editor::render(
                buffer,
                comm_rect(area, y),
                &edit.editor,
                normal.bg(palette.surface0),
            );
        }
        y += 1;
        if let Some(message) = &comm.message {
            display(buffer, comm_rect(area, y), message, accent);
        }
    } else {
        let mut x = area.x;
        for (index, page) in Page::ALL.iter().enumerate() {
            let label = format!(" {} {} ", index + 1, page.label());
            let width = super::render::display_width(&label).min(area.width);
            if x.saturating_add(width) > area.right() {
                x = area.x;
                y += 1;
            }
            if y >= area.bottom() {
                break;
            }
            let hit = Rect::new(x, y, width, 1);
            cap(buffer, hit, &label, comm.page == *page, palette);
            if !pending {
                view.actions
                    .push((hit, AcpUiAction::Communication(Action::Page(index))));
            }
            x = x.saturating_add(width + 1);
        }
        y += 2;
        if pending {
            let status = tr("Working", "处理中");
            display(buffer, comm_rect(area, y), status, accent);
        } else if !comm.loaded {
            display(
                buffer,
                comm_rect(area, y),
                tr(
                    "Could not load local communication settings. R retries.",
                    "无法加载本地通信设置。按 R 重试。",
                ),
                normal,
            );
            if let Some(message) = &comm.message {
                display(buffer, comm_rect(area, y + 1), message, accent);
            }
        } else {
            display(buffer, comm_rect(area, y), comm.page.description(), muted);
            y += 1;
            let status = if comm.saved != comm.draft {
                Some(tr("Unsaved changes", "有未保存的更改"))
            } else {
                None
            };
            if let Some(message) = comm.message.as_deref().or(status) {
                display(buffer, comm_rect(area, y), message, accent);
                y += 1;
            } else {
                y += 1;
            }
            if comm.page.has_agents() {
                let ids = comm.ids();
                if ids.is_empty() {
                    display(
                        buffer,
                        comm_rect(area, y),
                        if comm.page == Page::Memory {
                            tr("No signed-in agents.", "没有已登录的智能体。")
                        } else {
                            tr(
                                "No connected and signed-in ACP agents.",
                                "没有已接入且已登录的 ACP 智能体。",
                            )
                        },
                        muted,
                    );
                }
                let rows = area.bottom().saturating_sub(y) as usize;
                let start = comm.selected.saturating_sub(rows.saturating_sub(1));
                for (offset, (index, id)) in
                    ids.iter().enumerate().skip(start).take(rows).enumerate()
                {
                    let row = comm_rect(area, y + offset as u16);
                    let label = match comm.page {
                        Page::Block => format!(
                            "  [{}] {id}",
                            if comm.draft.blocked.iter().any(|item| item.as_str() == *id) {
                                "x"
                            } else {
                                " "
                            }
                        ),
                        Page::Fallback => format!(
                            "  {id} ,  {}",
                            comm.draft.fallbacks.get(*id).map_or_else(
                                || tr("(default)", "（默认）").to_owned(),
                                |order| order.join(", ")
                            )
                        ),
                        Page::Memory => {
                            let name = comm
                                .signed_in
                                .get(*id)
                                .filter(|name| !name.is_empty())
                                .map_or(*id, String::as_str);
                            if let Some(persona) = comm.draft.agents.get(*id) {
                                format!(
                                    "  {name}  |  {}: {}  |  {}: {}",
                                    tr("identity", "身份"),
                                    single_preview(&persona.identity, 16),
                                    tr("memory", "记忆"),
                                    single_preview(&persona.memory, 20)
                                )
                            } else {
                                format!("  {name}  |  {}", tr("(none)", "（未设置）"))
                            }
                        }
                        _ => String::new(),
                    };
                    let label = if comm.lead.as_deref() == Some(*id) {
                        format!("{label} | {}", tr("Main agent", "主智能体"))
                    } else {
                        label
                    };
                    cap(buffer, row, &label, index == comm.selected, palette);
                    view.actions
                        .push((row, AcpUiAction::Communication(Action::Agent(index))));
                }
            } else {
                let value = &comm.draft.rules;
                if value.is_empty() {
                    display(
                        buffer,
                        comm_rect(area, y),
                        tr("(default)", "（默认）"),
                        muted,
                    );
                } else {
                    draw_message_preview(buffer, area, y, value, normal);
                }
            }
        }
    }

    for (row, x, width, label, action) in footer_cells(footer.width, comm.footer_buttons()) {
        if row >= footer.height {
            break;
        }
        let hit = Rect::new(footer.x + x, footer.bottom() - 1 - row, width, 1);
        draw_footer_shortcut(buffer, hit, label, palette);
        if let Some(action) = action {
            view.actions.push((hit, AcpUiAction::Communication(action)));
        } else {
            view.cancel = hit;
        }
    }
    view
}

fn single_preview(text: &str, width: usize) -> String {
    use unicode_segmentation::UnicodeSegmentation;
    let mut used = 0;
    text.lines()
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("-")
        .graphemes(true)
        .take_while(|value| {
            used += super::render::display_width(value) as usize;
            used <= width
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_preserves_paragraphs_and_backslashes() {
        let text = "two\nlines and C:\\not-an-escape";
        assert_eq!(unescape(&escaped(text)), text);
    }

    #[test]
    fn only_eligible_agents_are_listed_and_fallback_order_is_selected() {
        let (send, response) = mpsc::channel();
        let mut settings = Settings {
            pending: Some(Pending {
                op: Operation::Load,
                response,
            }),
            ..Default::default()
        };
        let provider = |id: &str, acp: &str, login: &str| NativeAcpProvider {
            id: id.into(),
            acp_state: acp.into(),
            login_state: login.into(),
            cli_state: "installed".into(),
            ..Default::default()
        };
        send.send(Ok(NativeAcpSettings {
            communication: Some(Policy::default()),
            adapter: Some("a".into()),
            adapters: vec!["a".into(), "d".into()],
            providers: vec![
                provider("a", "verified", "logged-in"),
                provider("b", "configured", "logged-in"),
                provider("c", "verified", "logged-in"),
                provider("d", "detected", "logged-in"),
                provider("e", "configured", "unknown"),
            ],
            ..Default::default()
        }))
        .unwrap();
        assert!(settings.tick());
        assert_eq!(settings.ids(), ["a", "b", "c"]);
        settings.perform(Action::Toggle);
        assert_eq!(settings.draft.blocked, ["a"]);
        settings.perform(Action::Page(1));
        settings.perform(Action::Edit);
        assert_eq!(settings.picker.as_ref().unwrap().choices, ["b", "c"]);
        settings.perform(Action::Pick(1));
        settings.perform(Action::Pick(0));
        settings.perform(Action::Save);
        assert_eq!(settings.draft.fallbacks["a"], ["c", "b"]);
        settings.perform(Action::Page(2));
        assert_eq!(settings.ids(), ["a", "b", "c", "d"]);
        settings.perform(Action::EditMemory);
        assert!(settings
            .edit
            .as_ref()
            .is_some_and(|edit| matches!(&edit.field, Field::Memory(id) if id == "a")));
    }

    #[test]
    fn reentering_memory_refreshes_sign_in_without_deleting_saved_data() {
        let (send, response) = mpsc::channel();
        let mut settings = Settings {
            page: Page::Memory,
            loaded: true,
            pending: Some(Pending {
                op: Operation::Load,
                response,
            }),
            signed_in: BTreeMap::from([("old".into(), "Old".into())]),
            ..Default::default()
        };
        settings
            .draft
            .agents
            .entry("old".into())
            .or_default()
            .memory = "kept".into();
        send.send(Ok(NativeAcpSettings {
            communication: Some(Policy::default()),
            providers: vec![NativeAcpProvider {
                id: "new".into(),
                name: "New".into(),
                cli_state: "installed".into(),
                login_state: "logged-in".into(),
                ..Default::default()
            }],
            ..Default::default()
        }))
        .unwrap();
        assert!(settings.tick());
        assert_eq!(settings.ids(), ["new"]);
        assert_eq!(settings.draft.agents["old"].memory, "kept");
        assert!(settings.connected.is_empty());
    }

    #[test]
    fn footer_wraps_each_line_to_the_right_and_leaves_esc_bottom_right() {
        let settings = Settings {
            loaded: true,
            page: Page::Memory,
            signed_in: BTreeMap::from([("example".into(), "Example".into())]),
            ..Default::default()
        };
        let width = 31;
        let cells = footer_cells(width, settings.footer_buttons());
        assert!(settings.footer_height(width) > 1);
        let mut row_right = BTreeMap::new();
        for (row, x, cell_width, _, _) in &cells {
            let end = row_right.entry(*row).or_insert(0);
            *end = (*end).max(x + cell_width);
        }
        assert!(row_right.values().all(|right| *right == width));
        assert_eq!(cells[0].0, 0);
        assert_eq!(cells[0].4, None);
        assert_eq!(cells[0].1 + cells[0].2, width);
    }

    #[test]
    fn native_panel_has_exactly_four_clickable_pages_and_can_edit_rules() {
        let mut settings = Settings {
            loaded: true,
            ..Default::default()
        };
        let area = Rect::new(0, 0, 50, 14);
        let footer = Rect::new(0, 14, 50, 2);
        let palette = Palette::terminal_dark();
        let mut buffer = Buffer::empty(Rect::new(0, 0, 50, 16));
        let view = draw(&mut buffer, area, footer, &settings, &palette);
        let pages: Vec<_> = view
            .actions
            .iter()
            .filter_map(|(_, action)| match action {
                AcpUiAction::Communication(Action::Page(index)) => Some(*index),
                _ => None,
            })
            .collect();
        assert_eq!(pages, [0, 1, 2, 3]);
        assert!(!view.cancel.is_empty());
        settings.perform(Action::Page(3));
        settings.perform(Action::Edit);
        assert!(matches!(
            settings.edit.as_ref().map(|edit| &edit.field),
            Some(Field::Rules)
        ));
        assert!(draw(&mut buffer, area, footer, &settings, &palette)
            .cursor
            .is_some());
    }

    #[test]
    fn legacy_format_is_ignored_without_dropping_remaining_policy() {
        let json = serde_json::json!({"format":"old {text}","blocked":["worker"],"rules":"test"});
        let p: Policy = serde_json::from_value(json).unwrap();
        assert_eq!(p.blocked, ["worker"]);
        assert_eq!(p.rules, "test");
        assert!(serde_json::to_value(p).unwrap().get("format").is_none());
    }
}
