use super::*;
use crate::i18n::{self, tr};
use crossterm::event::{KeyCode, KeyModifiers};

pub(super) fn native_acp_settings(args: &[&str]) -> Result<NativeAcpSettings, String> {
    let helper = std::env::var_os("HERDR_ACP_SETTINGS_HELPER").ok_or(tr(
        "Start Herdr with Start-Herdr-ACP.cmd to load these settings.",
        "请从 Start-Herdr-ACP.cmd 启动以加载设置。",
    ))?;
    let helper = std::path::PathBuf::from(helper);
    if !helper.is_absolute() || !helper.is_file() {
        return Err(tr(
            "The ACP settings helper is unavailable.",
            "ACP 设置程序不可用。",
        )
        .into());
    }
    let mut process = std::process::Command::new("node");
    process.arg(helper).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        process.creation_flags(0x08000000);
    }
    let output = process.output().map_err(|error| {
        format!(
            "{} {error}",
            tr(
                "Could not launch the ACP settings helper:",
                "ACP 设置无法启动："
            )
        )
    })?;
    let response = serde_json::from_slice::<NativeAcpSettings>(&output.stdout);
    if let Ok(snapshot) = response.as_ref() {
        if let Some(error) = snapshot
            .error
            .as_ref()
            .filter(|_| snapshot.providers.is_empty())
        {
            return Err(error.clone());
        }
    }
    if !output.status.success() {
        return Err(tr(
            "Could not complete the ACP action. Check your local configuration and permissions.",
            "无法完成 ACP 操作，请检查本机配置和权限。",
        )
        .into());
    }
    response.map_err(|error| {
        format!(
            "{} {error}",
            tr("Invalid response from ACP settings:", "ACP 设置响应无效：")
        )
    })
}

use super::appearance::Appearance;

use crate::config::BUILT_IN_THEME_PRESETS;

pub(super) fn is_protected_theme_preset(id: &str) -> bool {
    matches!(id, "terminal-dark" | "terminal-light" | "terminal-blue")
}

pub(super) fn theme_choices(prefs: &Appearance) -> Vec<&str> {
    BUILT_IN_THEME_PRESETS
        .iter()
        .map(|&(id, _, _)| id)
        .filter(|id| {
            is_protected_theme_preset(id)
                || !prefs
                    .hidden_presets
                    .iter()
                    .any(|hidden| hidden.as_str() == *id)
        })
        .chain(
            prefs
                .themes
                .iter()
                .filter(|theme| theme.published)
                .map(|theme| theme.id.as_str()),
        )
        .collect()
}

pub(super) fn theme_label(name: &str, prefs: &Appearance) -> String {
    if let Some(label) = prefs.preset_names.get(name) {
        return label.clone();
    }
    if let Some(theme) = prefs.theme(name) {
        return theme.prompt.clone();
    }
    BUILT_IN_THEME_PRESETS
        .iter()
        .find(|&&(id, _, _)| id == name)
        .map(|&(_, en, zh)| tr(en, zh).to_owned())
        .unwrap_or_else(|| {
            format!(
                "{} {}",
                tr("Custom", "自定义"),
                name.strip_prefix("prompt-").unwrap_or(name)
            )
        })
}

fn theme_index(name: &str, prefs: &Appearance) -> usize {
    let key = crate::config::canonical_theme_name(name).unwrap_or(name);
    let choices = theme_choices(prefs);
    choices
        .iter()
        .position(|candidate| *candidate == key)
        .or_else(|| {
            let terminal =
                if Palette::from_name(key).is_some_and(|palette| palette.has_light_background()) {
                    "terminal-light"
                } else {
                    "terminal-dark"
                };
            choices.iter().position(|candidate| *candidate == terminal)
        })
        .unwrap_or(0)
}

fn indicator_index(style: crate::config::StatusIndicatorStyle) -> usize {
    usize::from(style == crate::config::StatusIndicatorStyle::Symbols)
}

fn toast_index(delivery: crate::config::ToastDelivery) -> usize {
    match delivery {
        crate::config::ToastDelivery::Off => 0,
        crate::config::ToastDelivery::Herdr => 1,
        crate::config::ToastDelivery::Terminal => 2,
        crate::config::ToastDelivery::System => 3,
    }
}

pub(super) fn integration_needs_install(info: &crate::api::schema::IntegrationInfo) -> bool {
    info.state == crate::api::schema::IntegrationState::Outdated
        || info.available && info.state == crate::api::schema::IntegrationState::NotInstalled
}

pub(super) struct ConnectionRow<'a> {
    pub(super) provider: std::borrow::Cow<'a, NativeAcpProvider>,
    pub(super) integration: Option<&'a crate::api::schema::IntegrationInfo>,
}

fn provider_matches_integration(
    provider: &NativeAcpProvider,
    integration: &crate::api::schema::IntegrationInfo,
) -> bool {
    use crate::api::schema::IntegrationTarget;
    let ids: &[&str] = match integration.target {
        IntegrationTarget::Claude => &["claude-acp"],
        IntegrationTarget::Codex => &["codex-acp"],
        IntegrationTarget::AntigravityCli => &["agy"],
        IntegrationTarget::Qodercli => &["qoder", "qoder-cn"],
        _ => &[],
    };
    if ids.contains(&provider.id.as_str()) || provider.id == integration.command {
        return true;
    }
    // Match a manually imported CLI only when its actual resolved executable
    // or npm shim agrees, never because of a similar human-readable label.
    provider.cli_path.as_deref().is_some_and(|path| {
        let executable = path
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(path)
            .to_ascii_lowercase();
        let basename = executable
            .strip_suffix(".exe")
            .or_else(|| executable.strip_suffix(".cmd"))
            .or_else(|| executable.strip_suffix(".com"))
            .unwrap_or(&executable);
        basename == integration.command
            || (integration.target == IntegrationTarget::Qodercli
                && matches!(basename, "qodercli" | "qoder" | "qoderclicn" | "qodercn"))
    })
}

pub(super) fn cli_status(provider: &NativeAcpProvider) -> (&'static str, u8) {
    if provider.cli_state != "installed" {
        ("missing", 2)
    } else if provider.login_state == "logged-in" {
        ("logged-in", 0)
    } else {
        ("logged-out", 1)
    }
}

pub(super) fn connection_rows(settings: &ClientSettingsOverlay) -> Vec<ConnectionRow<'_>> {
    use std::borrow::Cow;
    if settings.acp_manage.page == AcpPage::Acp {
        let mut rows: Vec<_> = settings
            .acp
            .providers
            .iter()
            .filter(|provider| provider.cli_state == "installed")
            .map(|provider| ConnectionRow {
                provider: Cow::Borrowed(provider),
                integration: None,
            })
            .collect();
        rows.sort_by_cached_key(|row| row.provider.name.to_lowercase());
        return rows;
    }
    // A remote endpoint's integration scanner describes that endpoint, not the
    // local ACP settings helper's inventory.
    let providers = if settings.acp_manage.remote_hooks {
        &[][..]
    } else {
        settings.acp.providers.as_slice()
    };
    let matches = settings
        .integrations
        .iter()
        .map(|integration| {
            providers
                .iter()
                .enumerate()
                .filter(|(_, provider)| provider_matches_integration(provider, integration))
                .min_by_key(|(index, provider)| (provider.cli_state != "installed", *index))
                .map(|(index, _)| index)
        })
        .collect::<Vec<_>>();
    let mut rows = providers
        .iter()
        .enumerate()
        .map(|(index, provider)| {
            let integration = matches
                .iter()
                .position(|item| *item == Some(index))
                .map(|at| &settings.integrations[at]);
            let provider = if integration.is_some_and(|hook| {
                hook.available && hook.state == crate::api::schema::IntegrationState::NotInstalled
            }) && provider.cli_state != "installed"
            {
                let mut detected = provider.clone();
                detected.cli_state = "installed".into();
                Cow::Owned(detected)
            } else {
                Cow::Borrowed(provider)
            };
            ConnectionRow {
                provider,
                integration,
            }
        })
        .collect::<Vec<_>>();
    let has_grok_build = providers.iter().any(|provider| provider.id == "grok");
    for (index, integration) in settings.integrations.iter().enumerate() {
        // A stock or older server still advertises Cursor separately. On a
        // local CLI list with Grok Build, hide that legacy catalogue row
        // without changing its hook data or using it to infer Grok login.
        if has_grok_build && integration.target == crate::api::schema::IntegrationTarget::Cursor {
            continue;
        }
        // The former Integrations panel listed every supported target, even
        // when neither its CLI nor its hook is installed. Keep that inventory
        // in this single list; only suppress a row when it has already merged.
        if matches[index].is_none() {
            rows.push(ConnectionRow {
                provider: Cow::Owned(NativeAcpProvider {
                    id: format!("hook:{}", integration.command),
                    name: integration.label.clone(),
                    cli_state: if integration.available {
                        "installed"
                    } else {
                        "missing"
                    }
                    .into(),
                    ..NativeAcpProvider::default()
                }),
                integration: Some(integration),
            });
        }
    }
    rows.sort_by_cached_key(|row| {
        (
            cli_status(&row.provider).1,
            row.provider.name.to_ascii_lowercase(),
        )
    });
    rows
}

pub(super) fn selected_connection_id(settings: &ClientSettingsOverlay) -> Option<String> {
    connection_rows(settings)
        .get(settings.selected)
        .map(|row| row.provider.id.clone())
}

pub(super) fn select_connection_id(settings: &mut ClientSettingsOverlay, preferred: Option<&str>) {
    let rows = connection_rows(settings);
    let index = rows
        .iter()
        .position(|row| Some(row.provider.id.as_str()) == preferred)
        .unwrap_or_else(|| settings.selected.min(rows.len().saturating_sub(1)));
    settings.selected = index;
}

impl ClientShellState {
    pub(super) fn open_settings_overlay(&mut self) {
        self.overlay = Some(ClientShellOverlay::Settings(Box::new(
            ClientSettingsOverlay {
                section: ClientSettingsSection::Theme,
                selected: theme_index(&self.config.theme_name, &self.config.appearance),
                appearance_editor: Default::default(),
                appearance: self.config.appearance.clone(),
                original_theme_name: self.config.theme_name.clone(),
                original_palette: self.config.palette.clone(),
                theme_preview: None,
                integrations: Vec::new(),
                integration_messages: Vec::new(),
                loading_integrations: false,
                installing_integrations: false,
                acp: NativeAcpSettings {
                    language: i18n::language().into(),
                    ..NativeAcpSettings::default()
                },
                acp_message: None,
                acp_manage: AcpManage {
                    setup: self.config.startup_onboarding
                        && self.config.acp_profile
                        && self.active_endpoint_id.is_local(),
                    remote_hooks: !self.active_endpoint_id.is_local(),
                    ..AcpManage::default()
                },
            },
        )));
    }

    fn selected_index_for_settings_section(&self, section: ClientSettingsSection) -> usize {
        match section {
            ClientSettingsSection::Theme => {
                theme_index(&self.config.theme_name, &self.config.appearance)
            }
            ClientSettingsSection::Indicators => indicator_index(self.config.status_indicators),
            ClientSettingsSection::Sound => usize::from(!self.config.sound_enabled),
            ClientSettingsSection::Toast => toast_index(self.config.toast_delivery),
            ClientSettingsSection::AcpLanguage | ClientSettingsSection::Connections => 0,
        }
    }

    pub(super) fn select_settings_section(
        &mut self,
        section: ClientSettingsSection,
        outcome: &mut ClientShellInput,
    ) {
        if matches!(self.overlay.as_ref(), Some(ClientShellOverlay::Settings(settings))
            if settings.acp_manage.busy.is_some()
                || settings.acp_manage.edit.is_some()
                || settings.acp_manage.confirm.is_some())
        {
            return;
        }
        let selected = self.selected_index_for_settings_section(section);
        if let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() {
            settings.section = section;
            settings.selected = selected;
            settings.acp_message = None;
            if section == ClientSettingsSection::AcpLanguage {
                settings.acp.language = i18n::language().into();
                settings.selected = usize::from(!i18n::is_zh());
            }
        }
        if section == ClientSettingsSection::Connections {
            let (cli, inventory) = match self.overlay.as_ref() {
                Some(ClientShellOverlay::Settings(settings)) => (
                    settings.acp_manage.page == AcpPage::Cli,
                    settings.acp.providers.is_empty(),
                ),
                _ => (false, false),
            };
            if cli {
                self.queue_integration_list(outcome, true);
            }
            if inventory {
                self.handle_acp_action(AcpUiAction::Scan, outcome);
            }
        }
        outcome.repaint = true;
    }

    fn move_settings_section(&mut self, delta: isize, outcome: &mut ClientShellInput) {
        let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_ref() else {
            return;
        };
        let current = ClientSettingsSection::ALL
            .iter()
            .position(|section| *section == settings.section)
            .unwrap_or(0);
        let next = (current as isize + delta).rem_euclid(ClientSettingsSection::ALL.len() as isize)
            as usize;
        self.select_settings_section(ClientSettingsSection::ALL[next], outcome);
    }

    fn settings_choice_count(&self) -> usize {
        match self.overlay.as_ref() {
            Some(ClientShellOverlay::Settings(settings)) => match settings.section {
                ClientSettingsSection::Theme => theme_choices(&settings.appearance).len(),
                ClientSettingsSection::Indicators | ClientSettingsSection::Sound => 2,
                ClientSettingsSection::Toast => 4,
                ClientSettingsSection::AcpLanguage => 2,
                ClientSettingsSection::Connections => connection_rows(settings).len(),
            },
            _ => 0,
        }
    }

    pub(super) fn move_settings_selection(&mut self, delta: isize) {
        let count = self.settings_choice_count();
        let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() else {
            return;
        };
        if settings.acp_manage.confirm.is_some()
            || settings.acp_manage.edit.is_some()
            || settings.acp_manage.busy.is_some()
        {
            return;
        }
        if count == 0 {
            settings.selected = 0;
            return;
        }
        settings.selected = (settings.selected as isize + delta)
            .clamp(0, count.saturating_sub(1) as isize) as usize;
        if settings.section == ClientSettingsSection::Theme {
            self.preview_selected_theme();
        }
    }

    pub(super) fn select_settings_choice(&mut self, index: usize) {
        let count = self.settings_choice_count();
        if let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() {
            if settings.acp_manage.confirm.is_some()
                || settings.acp_manage.edit.is_some()
                || settings.acp_manage.busy.is_some()
            {
                return;
            }
            if count > 0 {
                settings.selected = index.min(count - 1);
            }
        }
        if matches!(
                   self.overlay.as_ref(),
        Some(ClientShellOverlay::Settings(settings)) if matches!(settings.section, ClientSettingsSection::Theme)
               )
        {
            self.preview_selected_theme();
        }
    }

    fn preview_selected_theme(&mut self) {
        let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() else {
            return;
        };
        let themes = theme_choices(&settings.appearance);
        let Some(&name) = themes.get(settings.selected) else {
            return;
        };
        settings.theme_preview = Some(name.to_owned());
        self.config.theme_name = name.to_owned();
        self.config.palette = settings
            .appearance
            .theme(name)
            .map(|theme| theme.palette())
            .unwrap_or_else(|| {
                crate::app::client_palette_for_theme(&self.config.theme_runtime, name)
            });
    }

    pub(super) fn cancel_settings_overlay(&mut self) {
        if matches!(self.overlay.as_ref(), Some(ClientShellOverlay::Settings(settings))
            if settings.acp_manage.busy.is_some())
        {
            return;
        }
        if let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() {
            if settings.appearance_editor.cancel_prompt() {
                return;
            }
            let editing = settings.acp_manage.edit.take().is_some();
            let confirming = settings.acp_manage.confirm.take().is_some();
            settings.acp_manage.proposal = None;
            if editing || confirming {
                settings.acp_message = None;
                return;
            }
        }
        let Some(ClientShellOverlay::Settings(settings)) = self.overlay.take() else {
            return;
        };
        self.config.theme_name = settings.original_theme_name;
        self.config.palette = settings.original_palette;
    }

    fn save_settings_edit(
        &mut self,
        edit: crate::config::ConfigEdit<'_>,
        outcome: &mut ClientShellInput,
    ) -> bool {
        // A preset swaps the local base palette without touching the daemon or
        // its pane surfaces.
        let client_only_theme = matches!(&edit, crate::config::ConfigEdit::Theme(_));
        if let Err(error) = crate::config::write_edit(edit) {
            self.set_endpoint_error(error);
            outcome.repaint = true;
            return false;
        }
        self.reload_client_config();
        if !client_only_theme {
            self.push_endpoint_method_with_kind(
                crate::api::schema::Method::ServerReloadConfig(
                    crate::api::schema::EmptyParams::default(),
                ),
                PendingEndpointKind::ReloadConfig,
                outcome,
            );
        }
        outcome.repaint = true;
        true
    }

    pub(super) fn commit_preset_choice(&mut self, close: bool, outcome: &mut ClientShellInput) {
        let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_ref() else {
            return;
        };
        if settings.section != ClientSettingsSection::Theme
            || settings.appearance_editor.page != super::appearance::Page::Presets
        {
            return;
        }
        let themes = theme_choices(&settings.appearance);
        let Some(&name) = themes.get(settings.selected) else {
            return;
        };
        let name = name.to_owned();
        if !close
            && !self.config.theme_runtime.auto_switch
            && crate::config::canonical_theme_name(&settings.original_theme_name)
                == Some(name.as_str())
        {
            return;
        }
        let committed = if self.config.appearance.theme(&name).is_some() {
            let mut prefs = self.config.appearance.clone();
            prefs.active_theme = Some(name.clone());
            self.save_theme_preferences(prefs, outcome)
        } else if let Some(builtin) = crate::config::canonical_theme_name(&name) {
            if !self.save_settings_edit(crate::config::ConfigEdit::Theme(builtin), outcome) {
                return;
            }
            if self.config.appearance.active_theme.is_some() {
                let mut prefs = self.config.appearance.clone();
                prefs.active_theme = None;
                self.save_theme_preferences(prefs, outcome)
            } else {
                if let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() {
                    settings.theme_preview = None;
                }
                self.refresh_host_palette();
                true
            }
        } else {
            false
        };
        if committed {
            if close {
                self.overlay = None;
            } else if let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() {
                settings.theme_preview = None;
            }
        }
    }

    pub(super) fn apply_settings_choice(&mut self, outcome: &mut ClientShellInput) {
        if self.submit_appearance_prompt(outcome) {
            return;
        }
        let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_ref() else {
            return;
        };
        let section = settings.section;
        let selected = settings.selected;
        match section {
            ClientSettingsSection::Theme => self.commit_preset_choice(true, outcome),
            ClientSettingsSection::Indicators => {
                let style = if selected == 0 {
                    crate::config::StatusIndicatorStyle::Dots
                } else {
                    crate::config::StatusIndicatorStyle::Symbols
                };
                self.save_settings_edit(
                    crate::config::ConfigEdit::StatusIndicators(style),
                    outcome,
                );
            }
            ClientSettingsSection::Sound => {
                self.save_settings_edit(crate::config::ConfigEdit::Sound(selected == 0), outcome);
            }
            ClientSettingsSection::Toast => {
                let delivery = match selected {
                    0 => crate::config::ToastDelivery::Off,
                    1 => crate::config::ToastDelivery::Herdr,
                    2 => crate::config::ToastDelivery::Terminal,
                    _ => crate::config::ToastDelivery::System,
                };
                self.save_settings_edit(
                    crate::config::ConfigEdit::ToastDelivery(delivery),
                    outcome,
                );
            }
            ClientSettingsSection::AcpLanguage => {
                let result =
                    native_acp_settings(&["language", if selected == 0 { "zh-CN" } else { "en" }]);
                if let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() {
                    match result {
                        Ok(snapshot) => {
                            i18n::set_language(&snapshot.language);
                            if settings.acp_manage.setup {
                                self.open_connection_cli(outcome);
                                outcome.repaint = true;
                                return;
                            }
                            settings.acp.language = snapshot.language;
                            settings.acp_message = Some(
                                tr(
                                    "Saved. Herdr's interface language changed.",
                                    "已保存。Herdr 界面语言已切换。",
                                )
                                .into(),
                            );
                        }
                        Err(error) => settings.acp_message = Some(error),
                    }
                }
                outcome.repaint = true;
            }
            ClientSettingsSection::Connections => {
                let rows = connection_rows(settings);
                let selected_row = rows.get(settings.selected);
                let row = selected_row.map(|row| row.provider.as_ref());
                let action = if settings.acp_manage.edit.is_some() {
                    AcpUiAction::Submit
                } else if settings.acp_manage.confirm.is_some() {
                    AcpUiAction::Accept
                } else if settings.acp_manage.page == AcpPage::Cli {
                    if row.is_some_and(|row| row.cli_state == "missing" && row.download.is_some()) {
                        AcpUiAction::Download
                    } else if selected_row
                        .and_then(|row| row.integration)
                        .is_some_and(integration_needs_install)
                    {
                        AcpUiAction::InstallHook
                    } else {
                        return;
                    }
                } else if row
                    .is_some_and(|row| matches!(row.acp_state.as_str(), "configured" | "verified"))
                {
                    AcpUiAction::SetLead
                } else {
                    AcpUiAction::Create
                };
                drop(rows);
                self.handle_acp_action(action, outcome);
            }
        }
    }

    pub(super) fn open_connection_cli(&mut self, outcome: &mut ClientShellInput) {
        if let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() {
            settings.acp_manage.page = AcpPage::Cli;
        }
        self.select_settings_section(ClientSettingsSection::Connections, outcome);
    }

    pub(super) fn queue_integration_list(
        &mut self,
        outcome: &mut ClientShellInput,
        clear_messages: bool,
    ) {
        if let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() {
            if settings.loading_integrations {
                return;
            }
            settings.acp_manage.remote_hooks = !self.active_endpoint_id.is_local();
            settings.loading_integrations = true;
            if clear_messages {
                settings.integration_messages.clear();
            }
        }
        if !self.push_endpoint_method_with_kind(
            crate::api::schema::Method::IntegrationList(crate::api::schema::EmptyParams::default()),
            PendingEndpointKind::IntegrationList,
            outcome,
        ) {
            if let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() {
                settings.loading_integrations = false;
            }
        }
    }

    pub(super) fn install_connection_hook(&mut self, outcome: &mut ClientShellInput) {
        if self.pending_integration_installs > 0 {
            return;
        }
        let target = match self.overlay.as_ref() {
            Some(ClientShellOverlay::Settings(settings))
                if settings.acp_manage.page == AcpPage::Cli =>
            {
                connection_rows(settings)
                    .get(settings.selected)
                    .and_then(|row| row.integration)
                    .filter(|hook| integration_needs_install(hook))
                    .map(|hook| hook.target)
            }
            _ => None,
        };
        let Some(target) = target else {
            return;
        };
        if let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() {
            settings.installing_integrations = true;
            settings.integration_messages.clear();
        }
        self.pending_integration_installs = usize::from(self.push_endpoint_method_with_kind(
            crate::api::schema::Method::IntegrationInstall(
                crate::api::schema::IntegrationInstallParams { target },
            ),
            PendingEndpointKind::IntegrationInstall,
            outcome,
        ));
        if self.pending_integration_installs == 0 {
            if let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() {
                settings.installing_integrations = false;
            }
        }
        outcome.repaint = true;
    }

    pub(super) fn handle_settings_endpoint_result(
        &mut self,
        kind: PendingEndpointKind,
        result: Result<crate::api::schema::ResponseResult, ClientShellEndpointError>,
    ) -> (bool, Vec<ClientShellAction>) {
        match kind {
            PendingEndpointKind::IntegrationList => {
                if let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() {
                    settings.loading_integrations = false;
                    match result {
                        Ok(crate::api::schema::ResponseResult::IntegrationList {
                            integrations,
                        }) => {
                            let preferred = selected_connection_id(settings);
                            settings.integrations = integrations;
                            if settings.section == ClientSettingsSection::Connections {
                                select_connection_id(settings, preferred.as_deref());
                            }
                        }
                        Ok(_) => {
                            self.set_endpoint_error(tr(
                                "endpoint returned an unexpected integration list result",
                                "端点返回了无法识别的集成列表",
                            ));
                        }
                        Err(_) => {}
                    }
                }
                (true, Vec::new())
            }
            PendingEndpointKind::IntegrationInstall => {
                let cancelled = result
                    .as_ref()
                    .is_err_and(|error| error.code.as_deref() == Some("endpoint_cancelled"));
                self.pending_integration_installs =
                    self.pending_integration_installs.saturating_sub(1);
                if let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() {
                    match result {
                        Ok(crate::api::schema::ResponseResult::IntegrationInstall {
                            details,
                            ..
                        }) => settings.integration_messages.extend(details.messages),
                        Ok(_) => settings.integration_messages.push(
                            tr(
                                "endpoint returned an unexpected integration result",
                                "端点返回了无法识别的集成结果",
                            )
                            .into(),
                        ),
                        Err(error) => settings.integration_messages.push(error.message),
                    }
                    settings.installing_integrations = self.pending_integration_installs > 0;
                }
                let actions = if !cancelled
                    && self.pending_integration_installs == 0
                    && matches!(self.overlay, Some(ClientShellOverlay::Settings(_)))
                {
                    let mut deferred = ClientShellInput::default();
                    self.queue_integration_list(&mut deferred, false);
                    deferred.actions
                } else {
                    Vec::new()
                };
                (true, actions)
            }
            _ => (false, Vec::new()),
        }
    }

    pub(super) fn route_settings_key(
        &mut self,
        key: &crate::input::TerminalKey,
        outcome: &mut ClientShellInput,
    ) -> bool {
        if !matches!(self.overlay, Some(ClientShellOverlay::Settings(_))) {
            return false;
        }
        let (code, modifiers) = crate::config::normalize_key_combo((key.code, key.modifiers));
        if self.route_appearance_key(key, code, modifiers, outcome) {
            return true;
        }
        if matches!(self.overlay.as_ref(), Some(ClientShellOverlay::Settings(settings))
            if settings.section == ClientSettingsSection::Connections)
            && self.route_acp_settings_key(key, code, modifiers, outcome)
        {
            return true;
        }
        if code == KeyCode::Esc {
            if !matches!(
                           self.overlay.as_ref(),
            Some(ClientShellOverlay::Settings(settings)) if settings.installing_integrations
                       )
            {
                self.cancel_settings_overlay();
                outcome.repaint = true;
            }
            return true;
        }
        if matches!(code, KeyCode::Tab | KeyCode::Right | KeyCode::Char('l'))
            && modifiers.is_empty()
        {
            self.move_settings_section(1, outcome);
            return true;
        }
        if matches!(code, KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h'))
            && modifiers.difference(KeyModifiers::SHIFT).is_empty()
        {
            self.move_settings_section(-1, outcome);
            return true;
        }
        if matches!(code, KeyCode::Up | KeyCode::Char('k')) && modifiers.is_empty() {
            self.move_settings_selection(-1);
            outcome.repaint = true;
            return true;
        }
        if matches!(code, KeyCode::Down | KeyCode::Char('j')) && modifiers.is_empty() {
            self.move_settings_selection(1);
            outcome.repaint = true;
            return true;
        }
        if matches!(code, KeyCode::Enter | KeyCode::Char(' ')) && modifiers.is_empty() {
            let is_language = matches!(self.overlay.as_ref(), Some(ClientShellOverlay::Settings(settings))
                if settings.section == ClientSettingsSection::AcpLanguage);
            if code == KeyCode::Enter || !is_language {
                self.apply_settings_choice(outcome);
            }
            return true;
        }
        true
    }
}
