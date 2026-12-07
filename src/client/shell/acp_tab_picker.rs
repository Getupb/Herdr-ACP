use super::*;
use crate::i18n::tr;
use crossterm::event::{KeyCode, KeyEventKind, MouseButton, MouseEvent, MouseEventKind};

#[derive(Debug)]
pub(super) struct ClientAcpTabPicker {
    params: crate::api::schema::TabCreateParams,
    boot_id: String,
    pub(super) choices: Vec<AcpTabChoice>,
    pub(super) selected: usize,
    pub(super) loading: Option<std::sync::mpsc::Receiver<Result<NativeAcpSettings, String>>>,
    pub(super) error: Option<String>,
}

#[derive(Debug)]
pub(super) struct AcpTabChoice {
    pub(super) adapter: Option<String>,
    pub(super) label: String,
    pub(super) is_main: bool,
}

impl AcpTabChoice {
    fn shell() -> Self {
        Self {
            adapter: None,
            label: tr("Plain terminal", "普通终端").into(),
            is_main: false,
        }
    }
}

fn valid_adapter_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 40
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn tab_choices(snapshot: NativeAcpSettings) -> Vec<AcpTabChoice> {
    let mut seen = std::collections::HashSet::new();
    let mut choices: Vec<_> = snapshot
        .providers
        .into_iter()
        .filter(|row| {
            row.cli_state == "installed"
                && row.login_state == "logged-in"
                && valid_adapter_id(&row.id)
                && seen.insert(row.id.clone())
        })
        .map(|row| {
            let label: String = row
                .name
                .chars()
                .filter(|ch| {
                    !ch.is_control()
                        && !matches!(*ch, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                })
                .take(60)
                .collect();
            AcpTabChoice {
                is_main: snapshot.adapter.as_deref() == Some(row.id.as_str()),
                label: if label.trim().is_empty() {
                    row.id.clone()
                } else {
                    label
                },
                adapter: Some(row.id),
            }
        })
        .collect();
    choices.sort_by_cached_key(|row| (!row.is_main, row.label.to_lowercase()));
    choices.push(AcpTabChoice::shell());
    choices
}

impl ClientShellState {
    pub(super) fn begin_acp_tab_picker(
        &mut self,
        mut params: crate::api::schema::TabCreateParams,
        outcome: &mut ClientShellInput,
    ) -> bool {
        if !self.endpoint_is_online(&self.active_endpoint_id) {
            outcome.repaint |= self.report_acp_tab_error(
                tr("The local session is not ready.", "本机会话尚未就绪。").into(),
            );
            return false;
        }
        let Some(snapshot) = self.snapshot.as_deref() else {
            return false;
        };
        if params.workspace_id.is_none() {
            params.workspace_id = snapshot.focused_workspace_id.clone();
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let task = std::thread::Builder::new()
            .name("herdr-acp-tab-choices".into())
            .spawn(move || {
                let _ = tx.send(super::settings::native_acp_settings(&["choices"]));
            });
        let (loading, error) = match task {
            Ok(_) => (Some(rx), None),
            Err(error) => (
                None,
                Some(format!(
                    "{} {error}",
                    tr("Could not load signed-in CLIs:", "无法读取 ACP 智能体："),
                )),
            ),
        };
        self.overlay = Some(ClientShellOverlay::AcpTabPicker(ClientAcpTabPicker {
            params,
            boot_id: snapshot.boot_id.clone(),
            choices: vec![AcpTabChoice::shell()],
            selected: 0,
            loading,
            error,
        }));
        self.chrome_drag = None;
        outcome.repaint = true;
        true
    }

    pub(crate) fn tick_acp_tab_picker(&mut self) -> bool {
        use std::sync::mpsc::TryRecvError;
        let Some(ClientShellOverlay::AcpTabPicker(picker)) = self.overlay.as_mut() else {
            return false;
        };
        let Some(loading) = picker.loading.as_ref() else {
            return false;
        };
        let result = match loading.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                Err(tr("The CLI list helper stopped.", "ACP 列表读取程序已停止。").into())
            }
        };
        picker.loading = None;
        match result {
            Ok(snapshot) => picker.choices = tab_choices(snapshot),
            Err(error) => picker.error = Some(error),
        }
        true
    }

    fn choose_acp_tab(&mut self, index: usize, outcome: &mut ClientShellInput) {
        let Some(ClientShellOverlay::AcpTabPicker(picker)) = self.overlay.take() else {
            return;
        };
        let Some(choice) = picker.choices.get(index) else {
            self.overlay = Some(ClientShellOverlay::AcpTabPicker(picker));
            return;
        };
        outcome.repaint = true;
        if !self.active_endpoint_id.is_local()
            || self
                .snapshot
                .as_deref()
                .is_none_or(|snapshot| snapshot.boot_id != picker.boot_id)
        {
            self.report_acp_tab_error(
                tr(
                    "The original local session changed. Open the tab menu again.",
                    "原本机会话已更改，请重新打开新建标签页菜单。",
                )
                .into(),
            );
            return;
        }
        if let Some(id) = choice.adapter.as_ref() {
            let mut params = picker.params;
            if params.label.is_none() {
                params.label = Some(choice.label.clone());
            }
            self.queue_selected_acp_tab(params, id.clone(), picker.boot_id, outcome);
        } else {
            self.push_stock_endpoint_method_with_kind(
                crate::api::schema::Method::TabCreate(picker.params),
                PendingEndpointKind::Generic,
                outcome,
            );
        }
    }

    pub(super) fn route_acp_tab_picker_key(
        &mut self,
        key: &crate::input::TerminalKey,
        outcome: &mut ClientShellInput,
    ) -> bool {
        let Some(ClientShellOverlay::AcpTabPicker(picker)) = self.overlay.as_mut() else {
            return false;
        };
        if key.kind == KeyEventKind::Release || !key.modifiers.is_empty() {
            return true;
        }
        match key.code {
            KeyCode::Esc => {
                self.overlay = None;
                outcome.repaint = true;
            }
            KeyCode::Enter if picker.loading.is_none() && key.kind == KeyEventKind::Press => {
                let selected = picker.selected;
                self.choose_acp_tab(selected, outcome);
            }
            KeyCode::Char('s') if key.kind == KeyEventKind::Press => {
                let shell_index = picker.choices.len() - 1;
                self.choose_acp_tab(shell_index, outcome);
            }
            KeyCode::Up | KeyCode::Char('k') => {
                picker.selected = picker.selected.saturating_sub(1);
                outcome.repaint = true;
            }
            KeyCode::Down | KeyCode::Tab | KeyCode::Char('j') => {
                picker.selected = (picker.selected + 1).min(picker.choices.len() - 1);
                outcome.repaint = true;
            }
            KeyCode::Home => {
                picker.selected = 0;
                outcome.repaint = true;
            }
            KeyCode::End => {
                picker.selected = picker.choices.len() - 1;
                outcome.repaint = true;
            }
            _ => {}
        }
        true
    }

    pub(super) fn route_acp_tab_picker_mouse(
        &mut self,
        mouse: MouseEvent,
        outcome: &mut ClientShellInput,
    ) -> bool {
        let Some(ClientShellOverlay::AcpTabPicker(picker)) = self.overlay.as_mut() else {
            return false;
        };
        let point = (mouse.column, mouse.row);
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some((_, index)) = self
                    .hits
                    .acp_tab_rows
                    .iter()
                    .copied()
                    .find(|(rect, _)| super::contains(*rect, point))
                {
                    self.choose_acp_tab(index, outcome);
                } else if super::contains(self.hits.overlay_cancel, point) {
                    self.overlay = None;
                    outcome.repaint = true;
                }
            }
            MouseEventKind::ScrollUp => {
                picker.selected = picker.selected.saturating_sub(1);
                outcome.repaint = true;
            }
            MouseEventKind::ScrollDown => {
                picker.selected = (picker.selected + 1).min(picker.choices.len() - 1);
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
    use crossterm::event::KeyModifiers;

    fn fixture() -> NativeAcpSettings {
        NativeAcpSettings {
            adapter: Some("doubao".into()),
            adapters: ["codex-acp", "doubao", "codex-acp", "bad id"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            providers: [
                ("codex-acp", "Codex", "installed", "logged-in"),
                ("doubao", "Doubao", "installed", "logged-in"),
                ("agy", "Antigravity", "installed", "logged-in"),
                ("codex-acp", "Duplicate", "installed", "logged-in"),
                ("unsigned", "Unsigned", "installed", "unknown"),
                ("old", "Old", "installed", "logged-out"),
                ("missing", "Missing", "missing", "logged-in"),
                ("bad id", "Bad", "installed", "logged-in"),
            ]
            .into_iter()
            .map(|(id, name, cli, login)| NativeAcpProvider {
                id: id.into(),
                name: name.into(),
                cli_state: cli.into(),
                login_state: login.into(),
                ..NativeAcpProvider::default()
            })
            .collect(),
            ..NativeAcpSettings::default()
        }
    }

    fn picker_shell() -> ClientShellState {
        let mut state = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
        let snapshot = super::super::tests::snapshot();
        let boot_id = snapshot.boot_id.clone();
        state.set_snapshot(Box::new(snapshot));
        state.overlay = Some(ClientShellOverlay::AcpTabPicker(ClientAcpTabPicker {
            params: crate::api::schema::TabCreateParams {
                workspace_id: Some("ws_1".into()),
                cwd: None,
                focus: true,
                label: None,
                env: Default::default(),
            },
            boot_id,
            choices: tab_choices(fixture()),
            selected: 0,
            loading: None,
            error: None,
        }));
        state
    }

    #[test]
    fn picker_defaults_to_main_dedupes_and_keeps_plain_shell() {
        let choices = tab_choices(fixture());
        assert_eq!(choices.len(), 4);
        assert_eq!(choices[0].adapter.as_deref(), Some("doubao"));
        assert!(choices[0].is_main);
        assert_eq!(choices[1].label, "Antigravity");
        assert_eq!(choices[1].adapter.as_deref(), Some("agy"));
        assert_eq!(choices[2].adapter.as_deref(), Some("codex-acp"));
        assert!(choices[3].adapter.is_none());
    }

    #[test]
    fn new_tab_picker_uses_opaque_borderless_cards_in_dark_and_light_themes() {
        for palette in [
            crate::app::state::Palette::terminal_dark(),
            crate::app::state::Palette::terminal_light(),
        ] {
            let state = picker_shell();
            let mut buffer = Buffer::empty(Rect::new(0, 0, 80, 25));
            for cell in &mut buffer.content {
                cell.set_symbol("x").set_style(
                    ratatui::style::Style::default()
                        .add_modifier(ratatui::style::Modifier::REVERSED),
                );
            }
            let rendered = super::super::render::render_client_overlay(
                &mut buffer,
                state.overlay.as_ref().unwrap(),
                state.snapshot.as_deref().unwrap(),
                &state.endpoints,
                &state.active_endpoint_id,
                &state.config.keybinds,
                &palette,
            )
            .unwrap();
            let expected = crate::ui::chrome_modal_palette(&palette);
            assert_eq!(rendered.acp_tab_rows.len(), 4);
            assert!(!rendered.cancel.is_empty());
            let area = rendered.area;
            for y in area.y..area.bottom() {
                for x in area.x..area.right() {
                    if x == area.x || x == area.right() - 1 || y == area.y || y == area.bottom() - 1
                    {
                        let cell = &buffer[(x, y)];
                        assert_eq!(cell.symbol(), " ");
                        assert_eq!(cell.bg, expected.panel_bg);
                        assert!(cell.modifier.is_empty());
                    }
                }
            }
            let selected = rendered.acp_tab_rows[0].0;
            assert_eq!(buffer[(selected.x, selected.y)].bg, palette.accent);
        }
    }

    #[test]
    fn picked_row_opens_a_tab_local_agent_without_changing_main() {
        let mut state = picker_shell();
        let mut buffer = Buffer::empty(Rect::new(0, 0, 80, 25));
        let rendered = super::super::render::render_client_overlay(
            &mut buffer,
            state.overlay.as_ref().unwrap(),
            state.snapshot.as_deref().unwrap(),
            &state.endpoints,
            &state.active_endpoint_id,
            &state.config.keybinds,
            &state.config.palette,
        )
        .unwrap();
        state.hits.acp_tab_rows = rendered.acp_tab_rows;
        let codex = state.hits.acp_tab_rows[2].0;
        let mut outcome = ClientShellInput::default();
        assert!(state.route_acp_tab_picker_mouse(
            MouseEvent {
                column: codex.x,
                row: codex.y,
                kind: MouseEventKind::Down(MouseButton::Left),
                modifiers: KeyModifiers::NONE
            },
            &mut outcome,
        ));
        assert!(state.overlay.is_none());
        let [ClientShellAction::OpenLocalAcpTab { params, label, .. }] = outcome.actions.as_slice()
        else {
            panic!("picker did not request a real ACP tab");
        };
        assert_eq!(
            params.env.get("HERDR_ACP_TAB_LEAD").map(String::as_str),
            Some("codex-acp")
        );
        assert_eq!(params.cwd.as_deref(), Some("/repo"));
        assert_eq!(params.workspace_id.as_deref(), Some("ws_1"));
        assert_eq!(label.as_deref(), Some("Codex"));
    }

    #[test]
    fn plain_shell_bypasses_picker_and_escape_opens_nothing() {
        let mut state = picker_shell();
        let mut outcome = ClientShellInput::default();
        state.choose_acp_tab(3, &mut outcome);
        assert!(state.overlay.is_none());
        let [ClientShellAction::Endpoint { request, .. }] = outcome.actions.as_slice() else {
            panic!("plain choice must request a normal terminal tab");
        };
        assert!(matches!(
            request.method,
            crate::api::schema::Method::TabCreate(_)
        ));

        let mut state = picker_shell();
        let mut outcome = ClientShellInput::default();
        state.route_acp_tab_picker_key(
            &crate::input::TerminalKey::new(KeyCode::Esc, KeyModifiers::NONE),
            &mut outcome,
        );
        assert!(state.overlay.is_none());
        assert!(outcome.actions.is_empty());
    }
}
