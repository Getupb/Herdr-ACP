use super::settings::{connection_rows, select_connection_id, selected_connection_id};
use super::*;
use crate::i18n::tr;
use crossterm::event::{KeyCode, KeyEventKind, KeyModifiers};

impl ClientShellState {
    pub(super) fn insert_acp_settings_text(&mut self, text: &str) -> bool {
        let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() else {
            return false;
        };
        if let Some(edit) = settings.acp_manage.edit.as_mut() {
            if settings.acp_manage.busy.is_none() && text.len() <= 8192 {
                edit.fields[edit.field].insert(text);
            }
            return true;
        }
        false
    }

    pub(super) fn route_acp_settings_key(
        &mut self,
        key: &crate::input::TerminalKey,
        code: KeyCode,
        modifiers: KeyModifiers,
        outcome: &mut ClientShellInput,
    ) -> bool {
        let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() else {
            return false;
        };
        if key.kind == KeyEventKind::Release || settings.acp_manage.busy.is_some() {
            return true;
        }
        let action = if let Some(edit) = settings.acp_manage.edit.as_mut() {
            match code {
                KeyCode::Esc => AcpUiAction::CancelEdit,
                KeyCode::Enter if modifiers.is_empty() => AcpUiAction::Submit,
                KeyCode::Tab if !modifiers.contains(KeyModifiers::SHIFT) => {
                    AcpUiAction::EditField((edit.field + 1) % 3)
                }
                KeyCode::BackTab | KeyCode::Tab => AcpUiAction::EditField((edit.field + 2) % 3),
                _ => {
                    if edit.fields[edit.field].as_str().len() < 8192
                        || !matches!(code, KeyCode::Char(_))
                    {
                        edit.fields[edit.field].handle_key(key);
                    }
                    outcome.repaint = true;
                    return true;
                }
            }
        } else if settings.acp_manage.confirm.is_some() {
            match code {
                KeyCode::Esc => AcpUiAction::CancelEdit,
                KeyCode::Enter if modifiers.is_empty() => AcpUiAction::Accept,
                _ => return true,
            }
        } else if modifiers.is_empty() {
            match code {
                KeyCode::Char('1') => AcpUiAction::AcpPage,
                KeyCode::Char('2') => AcpUiAction::CliPage,
                KeyCode::Char('o') => AcpUiAction::Logout,
                KeyCode::Char('s') => AcpUiAction::Login,
                KeyCode::Char('h') if settings.acp_manage.page == AcpPage::Cli => {
                    AcpUiAction::InstallHook
                }
                KeyCode::Char('r') if settings.acp_manage.page == AcpPage::Acp => AcpUiAction::Scan,
                KeyCode::Char('r') => AcpUiAction::Refresh,
                KeyCode::Char('a') => AcpUiAction::Manual,
                KeyCode::Char('c') => AcpUiAction::Create,
                KeyCode::Char('u') => AcpUiAction::Docs,
                KeyCode::Char('g') => AcpUiAction::Assist,
                KeyCode::Char('d') => AcpUiAction::Download,
                _ => return false,
            }
        } else {
            return false;
        };
        self.handle_acp_action(action, outcome);
        true
    }

    pub(super) fn handle_acp_action(
        &mut self,
        action: AcpUiAction,
        outcome: &mut ClientShellInput,
    ) {
        let local = self.active_endpoint_id.is_local();
        if action == AcpUiAction::Refresh
            && matches!(self.overlay.as_ref(), Some(ClientShellOverlay::Settings(settings)) if settings.section == ClientSettingsSection::Connections && settings.acp_manage.page == AcpPage::Cli && settings.acp_manage.busy.is_none() && settings.acp_manage.edit.is_none() && settings.acp_manage.confirm.is_none())
        {
            self.queue_integration_list(outcome, false);
        }
        let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() else {
            return;
        };
        if settings.section != ClientSettingsSection::Connections
            || settings.acp_manage.busy.is_some()
        {
            return;
        }
        if settings.acp_manage.edit.is_some()
            && !matches!(
                action,
                AcpUiAction::CancelEdit | AcpUiAction::Submit | AcpUiAction::EditField(_)
            )
            || settings.acp_manage.confirm.is_some()
                && !matches!(action, AcpUiAction::CancelEdit | AcpUiAction::Accept)
        {
            return;
        }
        let row = connection_rows(settings)
            .get(settings.selected)
            .map(|row| row.provider.as_ref().clone());
        let row = row.as_ref();
        outcome.repaint = true;
        settings.acp_message = None;
        let mut started_action = action;
        let args = match action {
            AcpUiAction::AcpPage | AcpUiAction::CliPage => {
                let preferred = selected_connection_id(settings);
                let refresh = settings.acp.providers.is_empty();
                settings.acp_manage.page = if action == AcpUiAction::AcpPage {
                    AcpPage::Acp
                } else {
                    AcpPage::Cli
                };
                select_connection_id(settings, preferred.as_deref());
                if action == AcpUiAction::CliPage {
                    self.queue_integration_list(outcome, false);
                }
                if refresh {
                    self.handle_acp_action(AcpUiAction::Scan, outcome);
                }
                return;
            }
            AcpUiAction::InstallHook => {
                self.install_connection_hook(outcome);
                return;
            }
            AcpUiAction::CancelEdit => {
                settings.acp_manage.edit = None;
                settings.acp_manage.confirm = None;
                settings.acp_manage.proposal = None;
                return;
            }
            AcpUiAction::EditField(field) => {
                if let Some(edit) = settings.acp_manage.edit.as_mut() {
                    edit.field = field.min(edit.fields.len() - 1);
                }
                return;
            }
            AcpUiAction::Manual => {
                let id = row
                    .filter(|row| matches!(row.acp_state.as_str(), "none" | "broken"))
                    .map(|row| row.id.as_str())
                    .unwrap_or_default();
                settings.acp_manage.edit = Some(AcpEdit {
                    fields: [
                        TextEditor::new(id, !id.is_empty()),
                        TextEditor::default(),
                        TextEditor::new("[]", true),
                    ],
                    field: usize::from(!id.is_empty()),
                    assisted: false,
                });
                return;
            }
            AcpUiAction::Submit => {
                let Some(edit) = &settings.acp_manage.edit else {
                    return;
                };
                let [id, command, argv] = edit.fields.each_ref().map(|field| field.as_str().trim());
                if id.is_empty()
                    || command.is_empty()
                    || id.len() > 64
                    || command.len() > 4096
                    || argv.len() > 8192
                    || serde_json::from_str::<Vec<String>>(argv).is_err()
                {
                    settings.acp_message = Some(tr(
                        "Enter an ID, an executable, and a JSON array of argument strings (or []).",
                        "请填写 ID、可执行文件以及字符串参数数组（没有参数填 []）。",
                    ).into());
                    return;
                }
                vec!["register".into(), id.into(), command.into(), argv.into()]
            }
            AcpUiAction::Refresh | AcpUiAction::Scan => {
                if settings.acp_manage.remote_hooks && settings.acp_manage.page == AcpPage::Cli {
                    return;
                }
                if action == AcpUiAction::Refresh {
                    vec!["scan-cli".into()]
                } else {
                    vec!["inventory".into()]
                }
            }
            AcpUiAction::Logout => {
                let Some(row) = row.filter(|r| {
                    local
                        && r.can_login
                        && r.login_state == "logged-in"
                        && settings.acp_manage.page == AcpPage::Cli
                }) else {
                    return;
                };
                settings.acp_manage.confirm = Some(AcpUiAction::Logout);
                settings.acp_manage.proposal = Some(NativeAcpProposal {
                    id: row.id.clone(),
                    action: "logout".into(),
                    command: String::new(),
                    args: Vec::new(),
                });
                return;
            }
            AcpUiAction::Login => {
                if !local {
                    settings.acp_message = Some(
                        tr(
                            "Open the local Herdr session before signing in to a local CLI.",
                            "请切换到本机 Herdr 会话，再登录本机 CLI。",
                        )
                        .into(),
                    );
                    return;
                }
                let Some(row) = row.filter(|row| row.can_login && row.login_state != "logged-in")
                else {
                    settings.acp_message = Some(
                        tr(
                            "There is no built-in sign-in action for this CLI.",
                            "这个 CLI 没有内置登录入口。",
                        )
                        .into(),
                    );
                    return;
                };
                vec!["login".into(), row.id.clone()]
            }
            AcpUiAction::InstallWrapper => return,
            AcpUiAction::Assist => {
                if !local || settings.acp_manage.page != AcpPage::Acp {
                    return;
                }
                let Some(row) = row.filter(|row| {
                    row.cli_state == "installed"
                        && !matches!(row.acp_state.as_str(), "configured" | "verified")
                }) else {
                    return;
                };
                let Some(lead) = settings
                    .acp
                    .adapter
                    .as_ref()
                    .filter(|id| settings.acp.adapters.contains(id))
                else {
                    settings.acp_message = Some(
                        tr(
                            "Choose an available main agent before requesting assistance.",
                            "请先选择一个可用的主智能体，再请求协助。",
                        )
                        .into(),
                    );
                    return;
                };
                settings.acp_manage.confirm = Some(AcpUiAction::Assist);
                settings.acp_manage.proposal = Some(NativeAcpProposal {
                    id: row.id.clone(),
                    action: "assist-request".into(),
                    command: String::new(),
                    args: vec![lead.clone()],
                });
                return;
            }
            AcpUiAction::Accept => {
                let Some(confirm) = settings.acp_manage.confirm.take() else {
                    return;
                };
                let proposal = settings.acp_manage.proposal.take();
                let Some(target) = proposal
                    .as_ref()
                    .map(|p| p.id.as_str())
                    .or_else(|| row.map(|row| row.id.as_str()))
                else {
                    return;
                };
                if confirm == AcpUiAction::Logout {
                    let Some(provider) = settings.acp.providers.iter().find(|p| {
                        local && p.id == target && p.can_login && p.login_state == "logged-in"
                    }) else {
                        return;
                    };
                    let (id, name) = (provider.id.clone(), provider.name.clone());
                    self.open_cli_login_tab(&id, &name, true, outcome);
                    return;
                }
                if confirm == AcpUiAction::Assist {
                    let Some(staged) = proposal.as_ref().filter(|p| p.action == "assist-request")
                    else {
                        return;
                    };
                    let Some(expected_lead) = staged
                        .args
                        .first()
                        .filter(|lead| settings.acp.adapter.as_ref() == Some(*lead))
                    else {
                        settings.acp_message = Some(
                            tr(
                                "The main agent changed. Confirm again.",
                                "主智能体已变更，请重新确认。",
                            )
                            .into(),
                        );
                        return;
                    };
                    if !local || settings.acp_manage.page != AcpPage::Acp {
                        return;
                    }
                    started_action = AcpUiAction::Assist;
                    vec!["assistant".into(), target.into(), expected_lead.clone()]
                } else if let Some(reviewed) = proposal.as_ref().filter(|p| {
                    confirm == AcpUiAction::Create && p.action == "create" && !p.command.is_empty()
                }) {
                    vec![
                        "create".into(),
                        target.into(),
                        reviewed.command.clone(),
                        serde_json::to_string(&reviewed.args).unwrap_or_default(),
                    ]
                } else {
                    let operation = match confirm {
                        AcpUiAction::Download
                            if proposal.is_none()
                                && row.is_some_and(|r| r.cli_state == "installed") =>
                        {
                            "download-guide"
                        }
                        AcpUiAction::Download => "download",
                        AcpUiAction::Create => "create",
                        AcpUiAction::InstallWrapper => "install-wrapper",
                        _ => return,
                    };
                    vec![operation.into(), target.into()]
                }
            }
            AcpUiAction::Create
            | AcpUiAction::Docs
            | AcpUiAction::SetLead
            | AcpUiAction::Download => {
                let Some(row) = row else {
                    return;
                };
                let command = match action {
                    AcpUiAction::Create if row.can_create => "create",
                    AcpUiAction::Docs if row.doc.is_some() => "docs",
                    AcpUiAction::SetLead
                        if matches!(row.acp_state.as_str(), "configured" | "verified")
                            && settings.acp.adapters.contains(&row.id) =>
                    {
                        "adapter"
                    }
                    AcpUiAction::Download
                        if local
                            && settings.acp_manage.page == AcpPage::Cli
                            && row.download.is_some() =>
                    {
                        settings.acp_manage.confirm = Some(AcpUiAction::Download);
                        return;
                    }
                    _ => {
                        settings.acp_message = Some(
                            tr(
                                "That action is not available for this entry.",
                                "此条目不支持该操作。",
                            )
                            .into(),
                        );
                        return;
                    }
                };
                vec![command.into(), row.id.clone()]
            }
        };
        let login_provider = (action == AcpUiAction::Login).then(|| args[1].clone());
        let (tx, result) = std::sync::mpsc::channel();
        match std::thread::Builder::new()
            .name("herdr-acp-settings".into())
            .spawn(move || {
                let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
                let reply = super::settings::native_acp_settings(&borrowed).and_then(|snapshot| {
                    if borrowed[0] == "adapter" && snapshot.providers.is_empty() {
                        let mut updated = super::settings::native_acp_settings(&["inventory"])?;
                        updated.message = snapshot.message;
                        Ok(updated)
                    } else {
                        Ok(snapshot)
                    }
                });
                let _ = tx.send(reply);
            }) {
            Ok(_) => {
                settings.acp_manage.busy = Some(AcpPending {
                    action: started_action,
                    login_provider,
                    result,
                })
            }
            Err(error) => {
                settings.acp_message = Some(format!(
                    "{} {error}",
                    tr("Could not start ACP action:", "无法启动 ACP 操作：")
                ))
            }
        }
    }

    pub(crate) fn tick_acp_settings(&mut self, outcome: &mut ClientShellInput) -> bool {
        use std::sync::mpsc::TryRecvError;
        let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() else {
            return false;
        };
        let Some(pending) = settings.acp_manage.busy.as_ref() else {
            return false;
        };
        let action = pending.action;
        let login_provider = pending.login_provider.clone();
        let result = match pending.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                Err(tr("The ACP helper stopped.", "ACP 设置程序已停止。").into())
            }
        };
        settings.acp_manage.busy = None;
        match result {
            Err(error) => settings.acp_message = Some(error),
            Ok(mut snapshot) => {
                if action == AcpUiAction::Login {
                    if let Some(error) = snapshot.error.take() {
                        settings.acp_message = Some(error);
                    } else if let Some(provider) = settings.acp.providers.iter().find(|row| {
                        Some(row.id.as_str()) == login_provider.as_deref()
                            && Some(row.id.as_str()) == snapshot.login_provider.as_deref()
                            && row.can_login
                            && snapshot.login_launch.is_some()
                            && settings.section == ClientSettingsSection::Connections
                    }) {
                        let id = provider.id.clone();
                        let name = provider.name.clone();
                        self.open_cli_login_tab(&id, &name, false, outcome);
                    } else {
                        settings.acp_message = Some(
                            tr(
                                "The helper did not return a CLI sign-in action.",
                                "配置程序没有返回 CLI 登录入口。",
                            )
                            .into(),
                        );
                    }
                    return true;
                }
                if let Some(effort) = snapshot.effort.as_ref() {
                    settings.acp.effort = Some(effort.clone());
                }
                snapshot.providers.sort_by_key(|row| {
                    let acp = match row.acp_state.as_str() {
                        "verified" | "configured" => 0,
                        "detected" => 2,
                        "broken" => 3,
                        _ => 4,
                    };
                    let cli = match row.cli_state.as_str() {
                        "installed" => 0,
                        "unknown" => 1,
                        _ => 2,
                    };
                    (cli, acp)
                });

                let setup_complete = settings.acp_manage.setup
                    && action == AcpUiAction::SetLead
                    && snapshot.error.is_none();
                let initial = settings.acp.providers.is_empty();
                let old = selected_connection_id(settings);
                let submitted = if action == AcpUiAction::Submit && snapshot.error.is_none() {
                    settings
                        .acp_manage
                        .edit
                        .take()
                        .map(|edit| edit.fields[0].as_str().trim().to_owned())
                } else {
                    None
                };
                let proposed = snapshot.proposal.take();
                settings.acp_message = snapshot
                    .error
                    .take()
                    .or_else(|| snapshot.message.take())
                    .or_else(|| match action {
                        AcpUiAction::SetLead => {
                            Some(tr("Main agent saved.", "主智能体已保存。").into())
                        }
                        AcpUiAction::Create | AcpUiAction::Submit => {
                            Some(tr("ACP is connected.", "ACP 已接入。").into())
                        }
                        _ => None,
                    });
                if let Some(proposal) = proposed {
                    let confirm = match proposal.action.as_str() {
                        "manual-guide" => Some(AcpUiAction::Assist),
                        "create" => Some(AcpUiAction::Create),
                        "download" => Some(AcpUiAction::Download),
                        "install-wrapper" => Some(AcpUiAction::InstallWrapper),
                        _ => None,
                    };
                    if let Some(confirm) = confirm {
                        settings.acp_manage.confirm = Some(confirm);
                        settings.acp_manage.proposal = Some(proposal);
                    } else {
                        settings.acp_manage.edit = Some(AcpEdit {
                            fields: [
                                TextEditor::new(&proposal.id, false),
                                TextEditor::new(&proposal.command, false),
                                TextEditor::new(
                                    &serde_json::to_string(&proposal.args).unwrap_or_default(),
                                    true,
                                ),
                            ],
                            field: 1,
                            assisted: true,
                        });
                    }
                }
                if !snapshot.providers.is_empty() || action == AcpUiAction::Refresh {
                    let preferred = if initial {
                        snapshot.adapter.clone()
                    } else {
                        submitted.or(old)
                    };
                    if snapshot.effort.is_none() {
                        snapshot.effort = settings.acp.effort.take();
                    }
                    settings.acp = snapshot;
                    select_connection_id(settings, preferred.as_deref());
                }
                if setup_complete {
                    settings.acp_manage.setup = false;
                    self.persist_onboarding_completion();
                }
            }
        }
        true
    }

    fn open_cli_login_tab(
        &mut self,
        provider: &str,
        name: &str,
        logout: bool,
        outcome: &mut ClientShellInput,
    ) {
        use crate::api::schema::{PluginPaneOpenParams, PluginPanePlacement};
        let Some(snapshot) = self.snapshot.as_ref().filter(|_| {
            self.active_endpoint_id.is_local() && self.endpoint_is_online(&self.active_endpoint_id)
        }) else {
            if let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() {
                settings.acp_message = Some(
                    tr(
                        "The local Herdr session is not ready.",
                        "本机 Herdr 会话还未就绪。",
                    )
                    .into(),
                );
            }
            return;
        };
        let mut env = HashMap::from([("HERDR_ACP_LOGIN_PROVIDER".into(), provider.into())]);
        env.insert(
            "HERDR_ACP_ACCOUNT_ACTION".into(),
            if logout { "logout" } else { "login" }.into(),
        );
        if let Ok(path) = std::env::var("HERDR_ACP_TERMINAL_SETTINGS") {
            env.insert("HERDR_ACP_TERMINAL_SETTINGS".into(), path);
        }
        outcome.actions.push(ClientShellAction::OpenLocalAcpTab {
            boot_id: snapshot.boot_id.clone(),
            params: Box::new(PluginPaneOpenParams {
                plugin_id: "local.acp-team".into(),
                entrypoint: "login".into(),
                placement: Some(PluginPanePlacement::Tab),
                width: None,
                height: None,
                workspace_id: snapshot.focused_workspace_id.clone(),
                target_pane_id: None,
                direction: None,
                cwd: None,
                focus: false,
                env,
            }),
            label: Some(format!(
                "{} {name}",
                if logout {
                    tr("Sign out:", "退出登录：")
                } else {
                    tr("Sign in:", "登录：")
                }
            )),
            focus: true,
            workspace_main: None,
        });
        self.cancel_settings_overlay();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_with_missing_provider() -> ClientShellState {
        let mut state = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
        state.open_settings_overlay();
        if let Some(ClientShellOverlay::Settings(settings)) = &mut state.overlay {
            settings.section = ClientSettingsSection::Connections;
            settings.acp.providers.push(NativeAcpProvider {
                id: "example".into(),
                name: "Example".into(),
                cli_state: "missing".into(),
                acp_state: "none".into(),
                download: Some("https://example.org/installer".into()),
                ..NativeAcpProvider::default()
            });
        }
        state
    }

    fn queue_helper_reply(
        state: &mut ClientShellState,
        action: AcpUiAction,
        provider: Option<&str>,
        payload: serde_json::Value,
    ) {
        let Some(ClientShellOverlay::Settings(settings)) = state.overlay.as_mut() else {
            panic!("settings not open");
        };
        let (tx, result) = std::sync::mpsc::channel();
        tx.send(Ok(serde_json::from_value(payload).unwrap()))
            .unwrap();
        settings.acp_manage.busy = Some(AcpPending {
            action,
            login_provider: provider.map(str::to_owned),
            result,
        });
    }

    #[test]
    fn clean_acp_profile_starts_in_language_and_completes_after_saving_main() {
        let path =
            std::env::temp_dir().join(format!("herdr-acp-first-run-{}.toml", std::process::id()));
        let mut config =
            ClientShellConfig::from_config(&Config::default()).with_startup_onboarding(true);
        config.local_config_path = path.clone();
        config.acp_profile = true;
        let mut state = ClientShellState::new(config);
        state.set_snapshot(Box::new(super::super::tests::snapshot()));
        assert!(
            matches!(&state.overlay, Some(ClientShellOverlay::Settings(s))
            if s.section == ClientSettingsSection::AcpLanguage && s.acp_manage.setup)
        );
        let mut outcome = ClientShellInput::default();
        state.open_connection_cli(&mut outcome);
        assert!(
            matches!(&state.overlay, Some(ClientShellOverlay::Settings(s))
            if s.section == ClientSettingsSection::Connections && s.acp_manage.page == AcpPage::Cli)
        );
        queue_helper_reply(
            &mut state,
            AcpUiAction::SetLead,
            None,
            serde_json::json!({"error":"unavailable"}),
        );
        state.tick_acp_settings(&mut outcome);
        assert!(state.config.startup_onboarding);
        queue_helper_reply(
            &mut state,
            AcpUiAction::SetLead,
            None,
            serde_json::json!({"adapter":"fixture"}),
        );
        state.tick_acp_settings(&mut outcome);
        assert!(!state.config.startup_onboarding);
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("onboarding = false"));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn cli_logout_only_opens_the_account_tab_after_confirmation() {
        let mut state = state_with_missing_provider();
        state.set_snapshot(Box::new(super::super::tests::snapshot()));
        let Some(ClientShellOverlay::Settings(s)) = state.overlay.as_mut() else {
            panic!()
        };
        s.acp_manage.page = AcpPage::Cli;
        let provider = &mut s.acp.providers[0];
        provider.cli_state = "installed".into();
        provider.login_state = "logged-in".into();
        provider.can_login = true;
        let mut outcome = ClientShellInput::default();
        state.handle_acp_action(AcpUiAction::Logout, &mut outcome);
        state.handle_acp_action(AcpUiAction::CancelEdit, &mut outcome);
        state.handle_acp_action(AcpUiAction::Accept, &mut outcome);
        assert!(outcome.actions.is_empty());
        state.handle_acp_action(AcpUiAction::Logout, &mut outcome);
        assert!(outcome.actions.is_empty());
        state.handle_acp_action(AcpUiAction::Accept, &mut outcome);
        assert!(
            matches!(&outcome.actions[..], [ClientShellAction::OpenLocalAcpTab { params, .. }]
            if params.env["HERDR_ACP_LOGIN_PROVIDER"] == "example" && params.env["HERDR_ACP_ACCOUNT_ACTION"] == "logout")
        );
    }

    #[test]
    fn cli_login_opens_visible_local_tab_only_for_requested_provider() {
        let mut state = state_with_missing_provider();
        state.set_snapshot(Box::new(super::super::tests::snapshot()));
        let Some(ClientShellOverlay::Settings(settings)) = state.overlay.as_mut() else {
            panic!("settings not open");
        };
        settings.acp.providers[0].can_login = true;
        settings.acp.providers.push(NativeAcpProvider {
            id: "different".into(),
            name: "Different".into(),
            can_login: true,
            ..Default::default()
        });
        settings.selected = 1; // The row may change without changing the requested provider.
        let read_plan = |id| {
            serde_json::json!({
                "loginProvider":id, "loginLaunch":{"command":"NOT FOR THE SERVER","args":[]}
            })
        };
        let mut outcome = ClientShellInput::default();
        queue_helper_reply(
            &mut state,
            AcpUiAction::Login,
            Some("example"),
            read_plan("different"),
        );
        assert!(state.tick_acp_settings(&mut outcome));
        assert!(outcome.actions.is_empty());
        assert!(state.overlay.is_some());
        queue_helper_reply(
            &mut state,
            AcpUiAction::Login,
            Some("example"),
            read_plan("example"),
        );
        assert!(state.tick_acp_settings(&mut outcome));
        let [ClientShellAction::OpenLocalAcpTab { params, focus, .. }] = outcome.actions.as_slice()
        else {
            panic!("must open a visible login tab");
        };
        assert_eq!(params.entrypoint, "login");
        assert_eq!(
            params
                .env
                .get("HERDR_ACP_LOGIN_PROVIDER")
                .map(String::as_str),
            Some("example")
        );
        assert_eq!(
            params.placement,
            Some(crate::api::schema::PluginPanePlacement::Tab)
        );
        assert!(*focus);
        assert!(state.overlay.is_none());
    }

    #[test]
    fn agent_assist_stays_local_until_confirmed_and_cancels_cleanly() {
        let mut state = state_with_missing_provider();
        let Some(ClientShellOverlay::Settings(settings)) = state.overlay.as_mut() else {
            panic!("settings not open");
        };
        settings.acp.providers[0].cli_state = "installed".into();
        settings.acp.adapter = Some("main-acp".into());
        settings.acp.adapters.push("main-acp".into());
        let mut outcome = ClientShellInput::default();
        state.handle_acp_action(AcpUiAction::Assist, &mut outcome);
        let Some(ClientShellOverlay::Settings(settings)) = state.overlay.as_ref() else {
            panic!("settings not open");
        };
        assert_eq!(settings.acp_manage.confirm, Some(AcpUiAction::Assist));
        let staged = settings.acp_manage.proposal.as_ref().unwrap();
        assert_eq!(staged.id, "example");
        assert_eq!(staged.args, vec!["main-acp".to_owned()]);
        assert!(settings.acp_manage.busy.is_none());
        assert!(outcome.actions.is_empty());
        state.handle_acp_action(AcpUiAction::CancelEdit, &mut outcome);
        let Some(ClientShellOverlay::Settings(settings)) = state.overlay.as_ref() else {
            panic!("settings not open");
        };
        assert!(settings.acp_manage.confirm.is_none());
        assert!(settings.acp_manage.proposal.is_none());
        assert!(settings.acp_manage.busy.is_none());
    }

    #[test]
    fn manual_agent_guide_is_display_only_even_if_confirmed() {
        let mut state = state_with_missing_provider();
        let Some(ClientShellOverlay::Settings(settings)) = state.overlay.as_mut() else {
            panic!("settings not open");
        };
        settings.acp_manage.confirm = Some(AcpUiAction::Assist);
        settings.acp_manage.proposal = Some(NativeAcpProposal {
            id: "example".into(),
            action: "manual-guide".into(),
            command: "must-not-run".into(),
            args: vec!["advice".into()],
        });
        let mut outcome = ClientShellInput::default();
        state.handle_acp_action(AcpUiAction::Accept, &mut outcome);
        let Some(ClientShellOverlay::Settings(settings)) = state.overlay.as_ref() else {
            panic!("settings not open");
        };
        assert!(settings.acp_manage.confirm.is_none());
        assert!(settings.acp_manage.busy.is_none());
        assert!(outcome.actions.is_empty());
    }

    #[test]
    fn opening_download_requires_confirmation_and_can_cancel_without_installing() {
        let mut state = state_with_missing_provider();
        let mut outcome = ClientShellInput::default();
        state.handle_acp_action(AcpUiAction::CliPage, &mut outcome);
        state.handle_acp_action(AcpUiAction::Download, &mut outcome);
        let Some(ClientShellOverlay::Settings(settings)) = state.overlay.as_ref() else {
            panic!("ACP settings remain open");
        };
        assert_eq!(settings.acp_manage.confirm, Some(AcpUiAction::Download));
        assert!(settings.acp_manage.busy.is_none());
        state.handle_acp_action(AcpUiAction::CancelEdit, &mut outcome);
        let Some(ClientShellOverlay::Settings(settings)) = state.overlay.as_ref() else {
            panic!("ACP settings remain open after declining");
        };
        assert!(settings.acp_manage.confirm.is_none());
        assert!(settings.acp_manage.busy.is_none());
    }

    #[test]
    fn manual_form_accepts_windows_path_and_rejects_non_array_args_before_launch() {
        let mut state = state_with_missing_provider();
        if let Some(ClientShellOverlay::Settings(settings)) = &mut state.overlay {
            settings.acp.providers[0].cli_state = "installed".into();
        }
        let mut outcome = ClientShellInput::default();
        state.handle_acp_action(AcpUiAction::Manual, &mut outcome);
        assert!(state.modal_paste_target_active());
        assert!(state.insert_acp_settings_text(r"C:\Tools With Spaces\agent.exe"));
        state.handle_acp_action(AcpUiAction::EditField(2), &mut outcome);
        assert!(state.insert_acp_settings_text("{not-an-array}"));
        state.handle_acp_action(AcpUiAction::Submit, &mut outcome);
        let Some(ClientShellOverlay::Settings(settings)) = state.overlay.as_ref() else {
            panic!("Invalid input leaves the form open");
        };
        assert!(settings.acp_manage.busy.is_none());
        assert!(settings.acp_message.is_some());
        assert_eq!(
            settings.acp_manage.edit.as_ref().unwrap().fields[1].as_str(),
            r"C:\Tools With Spaces\agent.exe"
        );
    }
}
