use super::settings::{
    connection_actions, connection_rows, select_connection_id, selected_connection_id,
};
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
        if key.kind == KeyEventKind::Release || settings.acp_manage.blocking() {
            return true;
        }
        if settings.acp_manage.busy.is_some() && !matches!(code, KeyCode::Char('1' | '2')) {
            // Automatic discovery is not a modal operation. Other settings and Esc
            // remain usable, while actions on an unrefreshed provider are disabled.
            return !matches!(
                code,
                KeyCode::Esc | KeyCode::Tab | KeyCode::BackTab | KeyCode::Left | KeyCode::Right
            );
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
                KeyCode::Char('1') if modifiers.is_empty() => AcpUiAction::AcpPage,
                KeyCode::Char('2') if modifiers.is_empty() => AcpUiAction::CliPage,
                KeyCode::Char('f') if modifiers.is_empty() => AcpUiAction::PickAdapterDirectory,
                KeyCode::Tab | KeyCode::BackTab | KeyCode::Left | KeyCode::Right => return false,
                _ => return true,
            }
        } else if modifiers.is_empty() {
            match code {
                KeyCode::Char('1') => AcpUiAction::AcpPage,
                KeyCode::Char('2') => AcpUiAction::CliPage,
                KeyCode::Char('o') => AcpUiAction::Logout,
                KeyCode::Char('s') => AcpUiAction::Login,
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
        if let AcpUiAction::Communication(action) = action {
            self.handle_communication_action(action, outcome);
            return;
        }
        let local = self.active_endpoint_id.is_local();
        let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() else {
            return;
        };
        if settings.section != ClientSettingsSection::Connections
            || settings.acp_manage.blocking()
            || settings.acp_manage.busy.is_some()
                && !matches!(action, AcpUiAction::AcpPage | AcpUiAction::CliPage)
        {
            return;
        }
        if settings.acp_manage.edit.is_some()
            && !matches!(
                action,
                AcpUiAction::CancelEdit | AcpUiAction::Submit | AcpUiAction::EditField(_)
            )
            || settings.acp_manage.confirm.is_some()
                && !matches!(
                    action,
                    AcpUiAction::CancelEdit
                        | AcpUiAction::Accept
                        | AcpUiAction::PickAdapterDirectory
                        | AcpUiAction::AcpPage
                        | AcpUiAction::CliPage
                )
        {
            return;
        }
        if matches!(
            action,
            AcpUiAction::Docs
                | AcpUiAction::SetLead
                | AcpUiAction::Assist
                | AcpUiAction::Logout
                | AcpUiAction::Login
                | AcpUiAction::Download
        ) && !connection_actions(settings).contains(&action)
        {
            return;
        }
        let row = connection_rows(settings)
            .get(settings.selected)
            .map(|row| row.provider.as_ref().clone());
        let row = row.as_ref();
        outcome.repaint = true;
        settings.acp_message = None;
        if action == AcpUiAction::Login || action == AcpUiAction::Scan {
            settings.acp_manage.login_notice = None;
        }
        let mut started_action = action;
        let args = match action {
            AcpUiAction::Communication(_) => return,
            AcpUiAction::AcpPage | AcpUiAction::CliPage => {
                let preferred = selected_connection_id(settings);
                settings.acp_manage.confirm = None;
                settings.acp_manage.proposal = None;
                settings.acp_manage.login_open = None;
                settings.acp_manage.page = if action == AcpUiAction::AcpPage {
                    AcpPage::Acp
                } else {
                    AcpPage::Cli
                };
                select_connection_id(settings, preferred.as_deref());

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
            AcpUiAction::Scan if local => vec!["connections".into()],
            AcpUiAction::Scan => return,
            AcpUiAction::Logout => {
                let Some(row) = row.filter(|r| {
                    local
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
                    selection: None,
                });
                return;
            }
            AcpUiAction::Login => {
                if settings.acp_manage.login_open.is_some() {
                    return;
                }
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
                let Some(row) = row
                    .filter(|row| row.cli_state == "installed" && row.login_state != "logged-in")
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
                vec!["sign-in".into(), row.id.clone()]
            }
            AcpUiAction::InstallWrapper => return,
            AcpUiAction::PickAdapterDirectory => {
                #[cfg(windows)]
                if local
                    && settings.acp_manage.page == AcpPage::Acp
                    && matches!(
                        settings.acp_manage.confirm,
                        Some(AcpUiAction::InstallWrapper | AcpUiAction::Create)
                    )
                {
                    let Some(target) = settings
                        .acp_manage
                        .proposal
                        .as_ref()
                        .map(|p| p.id.clone())
                        .filter(|id| {
                            row.is_some_and(|r| &r.id == id)
                                && matches!(id.as_str(), "codex-acp" | "claude-acp" | "pi")
                        })
                    else {
                        return;
                    };
                    let initial = std::env::var("USERPROFILE").unwrap_or_default();
                    let title = tr("Choose an adapter folder to scan", "选择要扫描的适配器目录");
                    let (send, result) = std::sync::mpsc::channel();
                    if std::thread::Builder::new()
                        .name("herdr-acp-adapter-picker".into())
                        .spawn(move || {
                            let reply =
                                super::workspace_open::pick_windows_path(&initial, title, true)
                                    .and_then(|path| match path {
                                        Some(path) => super::settings::native_acp_settings(&[
                                            "find-adapter",
                                            &target,
                                            "directory",
                                            &path,
                                        ]),
                                        None => Ok(NativeAcpSettings::default()),
                                    });
                            let _ = send.send(reply);
                        })
                        .is_ok()
                    {
                        settings.acp_manage.busy = Some(AcpPending {
                            action,
                            login_provider: None,
                            login_deadline: None,
                            result,
                        });
                    } else {
                        settings.acp_message =
                            Some(tr("Could not open the picker.", "无法打开选择窗口。").into());
                    }
                }
                return;
            }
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
                let lead = settings
                    .acp
                    .adapter
                    .as_ref()
                    .filter(|id| settings.acp.adapters.contains(id));
                if !row.can_create && lead.is_none() {
                    // Keep manual registration inside Agent assist, without another row shortcut.
                    self.handle_acp_action(AcpUiAction::Manual, outcome);
                    if let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() {
                        settings.acp_message = Some(tr(
                            "No built-in ACP recipe. Enter a trusted command, or choose a main agent for help.",
                            "没有内置 ACP 方案。可手动填写可信命令，也可先选主智能体再请求协助。",
                        ).into());
                    }
                    return;
                }
                if row.can_create {
                    vec!["connect-plan".into(), row.id.clone()]
                } else {
                    settings.acp_manage.confirm = Some(AcpUiAction::Assist);
                    settings.acp_manage.proposal = Some(NativeAcpProposal {
                        id: row.id.clone(),
                        action: "assist-request".into(),
                        command: String::new(),
                        args: lead.cloned().into_iter().collect(),
                        selection: None,
                    });
                    return;
                }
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
                if confirm == AcpUiAction::SetLead {
                    let Some(reviewed) = proposal
                        .as_ref()
                        .filter(|p| p.action == "create-lead" && !p.command.is_empty())
                    else {
                        return;
                    };
                    if !local {
                        return;
                    }
                    started_action = AcpUiAction::SetLead;
                    vec![
                        "accept-lead".into(),
                        target.into(),
                        reviewed.command.clone(),
                        serde_json::to_string(&reviewed.args).unwrap_or_default(),
                    ]
                } else if confirm == AcpUiAction::Assist {
                    let Some(staged) = proposal.as_ref().filter(|p| p.action == "assist-request")
                    else {
                        return;
                    };
                    if !local || settings.acp_manage.page != AcpPage::Acp {
                        return;
                    }
                    let mut args = vec!["assistant".into(), target.into()];
                    if let Some(expected) = staged.args.first() {
                        if settings.acp.adapter.as_ref() != Some(expected) {
                            settings.acp_message = Some(
                                tr(
                                    "The main agent changed. Confirm again.",
                                    "主智能体已变更，请重新确认。",
                                )
                                .into(),
                            );
                            return;
                        }
                        args.push(expected.clone());
                    }
                    started_action = AcpUiAction::Assist;
                    args
                } else if confirm == AcpUiAction::Create
                    && proposal.as_ref().is_some_and(|p| p.selection.is_some())
                {
                    if !local {
                        return;
                    }
                    let reviewed = proposal.as_ref().unwrap();
                    let selection = reviewed.selection.as_ref().unwrap();
                    vec![
                        "accept-selected".into(),
                        target.into(),
                        selection.kind.clone(),
                        selection.path.clone(),
                        reviewed.command.clone(),
                        serde_json::to_string(&reviewed.args).unwrap_or_default(),
                        selection.fingerprint.clone(),
                    ]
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
                let command =
                    match action {
                        AcpUiAction::Create if row.can_create => "create",
                        AcpUiAction::Docs if local && !row.id.starts_with("hook:") => "docs",
                        AcpUiAction::Docs => {
                            settings.acp_message = Some(tr(
                            "See the provider’s official CLI documentation for setup and use.",
                            "安装和使用方法请参阅该工具的官方 CLI 文档。",
                        ).into());
                            return;
                        }
                        AcpUiAction::SetLead if local => "set-lead",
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
        let login_provider = (action == AcpUiAction::Login)
            .then(|| args.get(1).cloned())
            .flatten();
        let login_deadline = login_provider
            .as_ref()
            .map(|_| std::time::Instant::now() + std::time::Duration::from_secs(10));
        let (tx, result) = std::sync::mpsc::channel();
        match std::thread::Builder::new()
            .name("herdr-acp-settings".into())
            .spawn(move || {
                let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
                let _ = tx.send(super::settings::native_acp_settings(&borrowed));
            }) {
            Ok(_) => {
                settings.acp_manage.busy = Some(AcpPending {
                    action: started_action,
                    login_provider,
                    login_deadline,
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
        if self.tick_language_save() || self.tick_communication_settings() {
            return true;
        }
        use std::sync::mpsc::TryRecvError;
        let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() else {
            return false;
        };
        if let Some((id, _, when)) = settings.acp_manage.login_open.as_ref() {
            let still_here = settings.section == ClientSettingsSection::Connections
                && settings.acp_manage.page == AcpPage::Cli
                && selected_connection_id(settings).as_deref() == Some(id.as_str());
            if !still_here {
                settings.acp_manage.login_open = None;
            } else if std::time::Instant::now() >= *when {
                let (id, name, _) = settings.acp_manage.login_open.take().unwrap();
                self.open_cli_login_tab(&id, &name, false, outcome);
                return true;
            }
        }
        let Some(pending) = settings.acp_manage.busy.as_ref() else {
            return false;
        };
        let action = pending.action;
        let login_provider = pending.login_provider.clone();
        let timed_out = pending
            .login_deadline
            .is_some_and(|deadline| std::time::Instant::now() >= deadline);
        let result = match pending.result.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) if !timed_out => return false,
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(Err(
                    tr("The ACP helper stopped.", "ACP 配置程序已停止。").into()
                ))
            }
        };
        settings.acp_manage.busy = None;
        if action == AcpUiAction::Login {
            let old_selection = selected_connection_id(settings);
            let visible = settings.section == ClientSettingsSection::Connections
                && settings.acp_manage.page == AcpPage::Cli;
            let mut fallback = matches!(&result, None | Some(Err(_)));
            let mut success = false;
            if let Some(Ok(reply)) = result {
                if reply.error.is_none()
                    && reply.login_provider.as_deref() == login_provider.as_deref()
                {
                    if let Some((row, updated)) = settings
                        .acp
                        .providers
                        .iter_mut()
                        .find(|row| Some(row.id.as_str()) == login_provider.as_deref())
                        .and_then(|row| {
                            reply
                                .providers
                                .iter()
                                .find(|updated| updated.id == row.id)
                                .map(|updated| (row, updated))
                        })
                    {
                        success = updated.login_state == "logged-in";
                        row.model_check.clone_from(&updated.model_check);
                        if matches!(updated.login_state.as_str(), "logged-in" | "logged-out") {
                            row.login_state.clone_from(&updated.login_state);
                        }
                        fallback =
                            !success && updated.cli_state == "installed" && updated.can_login;
                    }
                }
            }
            select_connection_id(settings, old_selection.as_deref());
            let mut message = if success {
                tr("Signed in successfully", "已成功登录")
            } else {
                tr("Could not open the CLI", "无法打开 CLI")
            };
            let open =
                (visible && fallback && old_selection.as_deref() == login_provider.as_deref())
                    .then(|| {
                        settings.acp.providers.iter().find(|row| {
                            Some(row.id.as_str()) == login_provider.as_deref()
                                && row.cli_state == "installed"
                                && row.can_login
                                && row.login_state != "logged-in"
                        })
                    })
                    .flatten();
            if let Some(row) = open {
                // Paint this frame before transferring focus. The login entry
                // resolves the current vendor binary from the provider ID.
                message = tr("Opening", "正在打开");
                settings.acp_manage.login_open = Some((
                    row.id.clone(),
                    row.name.clone(),
                    std::time::Instant::now() + std::time::Duration::from_millis(900),
                ));
            }
            if visible {
                settings.acp_manage.login_notice = login_provider.map(|id| (id, message.into()));
            }
            return true;
        }
        if matches!(action, AcpUiAction::PickAdapterDirectory)
            && (settings.section != ClientSettingsSection::Connections
                || settings.acp_manage.page != AcpPage::Acp
                || !matches!(
                    settings.acp_manage.confirm,
                    Some(AcpUiAction::Create | AcpUiAction::InstallWrapper)
                ))
        {
            return true;
        }
        match result.expect("only sign-in has a deadline") {
            Err(error) => settings.acp_message = Some(error),
            Ok(mut snapshot) => {
                let succeeded = snapshot.error.is_none();
                if action == AcpUiAction::Scan
                    && settings.section != ClientSettingsSection::Connections
                {
                    // Avoid changing selection or notices on a settings page visited while scanning.
                    settings.acp = snapshot;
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
                        AcpUiAction::SetLead
                            if proposed.is_none() && snapshot.adapter.is_some() =>
                        {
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
                        "create" | "create-selected" => Some(AcpUiAction::Create),
                        "create-lead" => Some(AcpUiAction::SetLead),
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
                if !snapshot.providers.is_empty() || succeeded && action == AcpUiAction::Scan {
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

    #[test]
    fn assist_footer_is_clickable_and_top_or_connection_page_switch_cancels() {
        use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
        for action in [
            AcpUiAction::Accept,
            AcpUiAction::CancelEdit,
            AcpUiAction::CliPage,
            AcpUiAction::Manual,
        ] {
            let mut state = state_with_missing_provider();
            state.set_snapshot(Box::new(super::super::tests::snapshot()));
            state.set_pane_surface(super::super::tests::surface());
            if let Some(ClientShellOverlay::Settings(s)) = &mut state.overlay {
                s.acp.providers[0].cli_state = "installed".into();
                s.acp_manage.confirm = Some(AcpUiAction::Assist);
                s.acp_manage.proposal = Some(NativeAcpProposal {
                    id: "example".into(),
                    action: "manual-guide".into(),
                    args: vec!["Read the guide.".into()],
                    command: String::new(),
                    selection: None,
                });
            }
            state.compose(106, 40).unwrap();
            let hit = if action == AcpUiAction::Manual {
                state
                    .hits
                    .settings_tabs
                    .iter()
                    .find(|(_, section)| *section == ClientSettingsSection::Theme)
                    .unwrap()
                    .0
            } else {
                state
                    .hits
                    .acp_actions
                    .iter()
                    .find(|(_, candidate)| *candidate == action)
                    .unwrap()
                    .0
            };
            let mut outcome = ClientShellInput::default();
            state.handle_mouse(
                MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    column: hit.x,
                    row: hit.y,
                    modifiers: KeyModifiers::empty(),
                },
                &mut outcome,
            );
            assert!(outcome.actions.is_empty());
            let Some(ClientShellOverlay::Settings(s)) = &state.overlay else {
                panic!()
            };
            assert!(s.acp_manage.confirm.is_none());
            assert!(s.acp_manage.proposal.is_none());
            if action == AcpUiAction::CliPage {
                assert_eq!(s.acp_manage.page, AcpPage::Cli);
            }
            if action == AcpUiAction::Manual {
                assert_eq!(s.section, ClientSettingsSection::Theme);
            }
        }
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
            login_deadline: None,
            result,
        });
    }

    #[test]
    fn clean_acp_profile_starts_in_terminal_without_a_wizard() {
        let mut config =
            ClientShellConfig::from_config(&Config::default()).with_startup_onboarding(true);
        config.acp_profile = true;
        let mut state = ClientShellState::new(config);
        state.set_snapshot(Box::new(super::super::tests::snapshot()));
        assert!(!state.config.startup_onboarding);
        assert!(state.overlay.is_none());
        state.open_settings_overlay();
        assert!(
            matches!(&state.overlay, Some(ClientShellOverlay::Settings(s))
            if s.section == ClientSettingsSection::Theme)
        );
    }

    #[test]
    fn automatic_connection_discovery_does_not_trap_navigation() {
        let mut state = state_with_missing_provider();
        let (send, result) = std::sync::mpsc::channel::<Result<NativeAcpSettings, String>>();
        let Some(ClientShellOverlay::Settings(settings)) = state.overlay.as_mut() else {
            panic!()
        };
        settings.acp_manage.busy = Some(AcpPending {
            action: AcpUiAction::Scan,
            login_provider: None,
            login_deadline: None,
            result,
        });
        let mut outcome = ClientShellInput::default();
        state.select_settings_section(ClientSettingsSection::AcpLanguage, &mut outcome);
        assert!(
            matches!(&state.overlay, Some(ClientShellOverlay::Settings(s))
            if s.section == ClientSettingsSection::AcpLanguage)
        );
        send.send(Ok(NativeAcpSettings::default())).unwrap();
        assert!(state.tick_acp_settings(&mut outcome));
        assert!(
            matches!(&state.overlay, Some(ClientShellOverlay::Settings(s))
            if s.section == ClientSettingsSection::AcpLanguage)
        );
        state.cancel_settings_overlay();
        assert!(state.overlay.is_none());
    }

    #[test]
    fn login_test_marks_success_and_opens_only_the_matching_cli_on_failure() {
        for (status, returned, result, should_open) in [
            ("logged-in", "example", "passed", false),
            ("unknown", "other", "failed", false),
            ("unknown", "example", "missing", false),
            ("unknown", "example", "timeout", true),
            ("unknown", "example", "queued", true),
            ("unknown", "example", "failed", true),
        ] {
            let mut state = state_with_missing_provider();
            state.set_snapshot(Box::new(super::super::tests::snapshot()));
            if let Some(ClientShellOverlay::Settings(s)) = state.overlay.as_mut() {
                s.acp_manage.page = AcpPage::Cli;
                s.acp.providers[0].cli_state = "installed".into();
                s.acp.providers[0].login_state = "unknown".into();
                s.acp.providers[0].can_login = true;
                s.acp.adapter = Some("keep-lead".into());
            }
            let mut outcome = ClientShellInput::default();
            queue_helper_reply(
                &mut state,
                AcpUiAction::Login,
                Some("example"),
                serde_json::json!({
                    "providers": [{"id":"example","loginState":status,
                        "cliState":if result == "missing" {"missing"} else {"installed"},
                        "canLogin":result != "missing"}],
                    "loginProvider":returned
                }),
            );
            assert!(state.tick_acp_settings(&mut outcome));
            assert!(outcome.actions.is_empty());
            if let Some(ClientShellOverlay::Settings(s)) = &mut state.overlay {
                assert_eq!(s.acp_manage.login_open.is_some(), should_open);
                if let Some((_, _, when)) = &mut s.acp_manage.login_open {
                    *when = std::time::Instant::now();
                }
            }
            if should_open {
                assert!(state.tick_acp_settings(&mut outcome));
            }
            assert_eq!(outcome.actions.len(), usize::from(should_open));
            if should_open {
                assert!(
                    matches!(&outcome.actions[..], [ClientShellAction::OpenLocalAcpTab { params, .. }]
                    if params.env["HERDR_ACP_LOGIN_PROVIDER"] == "example" && params.entrypoint == "login")
                );
            } else {
                let Some(ClientShellOverlay::Settings(s)) = &state.overlay else {
                    panic!()
                };
                assert_eq!(s.acp.providers[0].login_state, status);
                assert_eq!(s.acp.adapter.as_deref(), Some("keep-lead"));
                if status == "logged-in" {
                    assert_eq!(
                        s.acp_manage.login_notice.as_ref().unwrap().1,
                        tr("Signed in successfully", "已成功登录")
                    );
                    assert!(connection_actions(s).contains(&AcpUiAction::Logout));
                    assert!(!connection_actions(s).contains(&AcpUiAction::Login));
                }
            }
        }
    }

    #[test]
    fn login_deadline_announces_opening_only_on_the_visible_cli_page() {
        for page in [AcpPage::Cli, AcpPage::Acp] {
            let mut state = state_with_missing_provider();
            state.set_snapshot(Box::new(super::super::tests::snapshot()));
            let (_tx, result) = std::sync::mpsc::channel();
            let Some(ClientShellOverlay::Settings(s)) = state.overlay.as_mut() else {
                panic!()
            };
            s.acp_manage.page = page;
            s.acp.providers[0].cli_state = "installed".into();
            s.acp.providers[0].login_state = "unknown".into();
            s.acp.providers[0].can_login = true;
            s.acp_manage.busy = Some(AcpPending {
                action: AcpUiAction::Login,
                login_provider: Some("example".into()),
                login_deadline: Some(std::time::Instant::now()),
                result,
            });
            let mut outcome = ClientShellInput::default();
            assert!(state.tick_acp_settings(&mut outcome));
            assert!(outcome.actions.is_empty());
            if let Some(ClientShellOverlay::Settings(s)) = &mut state.overlay {
                assert_eq!(s.acp_manage.login_notice.is_some(), page == AcpPage::Cli);
                if let Some((id, notice)) = &s.acp_manage.login_notice {
                    assert_eq!(id, "example");
                    assert_eq!(notice, tr("Opening", "正在打开"));
                    s.acp_manage.login_open.as_mut().unwrap().2 = std::time::Instant::now();
                }
            }
            assert_eq!(state.tick_acp_settings(&mut outcome), page == AcpPage::Cli);
            assert_eq!(outcome.actions.len(), usize::from(page == AcpPage::Cli));
        }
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
        settings.acp_manage.page = AcpPage::Cli;
        settings.acp.providers[0].cli_state = "installed".into();
        settings.acp.providers[0].can_login = true;
        settings.acp.providers.push(NativeAcpProvider {
            id: "different".into(),
            name: "Different".into(),
            can_login: true,
            ..Default::default()
        });
        settings.selected = 0;
        let read_plan = |id| {
            serde_json::json!({
                "providers":[{"id":id,"loginState":"logged-out","cliState":"installed","canLogin":true}],
                "loginProvider":id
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
        assert!(outcome.actions.is_empty());
        if let Some(ClientShellOverlay::Settings(settings)) = &mut state.overlay {
            settings.acp_manage.login_open.as_mut().unwrap().2 = std::time::Instant::now();
        }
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
            selection: None,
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
