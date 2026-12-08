use super::*;
use crate::api::schema::{Method, WorkspaceCreateParams, WorkspaceTarget};
use crate::i18n::tr;
use std::path::Path;

#[cfg(windows)]
type FolderResult = Result<Option<String>, String>;

#[cfg(windows)]
pub(super) struct FolderRequest {
    boot_id: String,
    result: std::sync::mpsc::Receiver<FolderResult>,
}

fn same_folder(left: &str, right: &str) -> bool {
    #[cfg(windows)]
    fn key(path: &str) -> String {
        let path = path.replace('/', "\\");
        let path = if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{unc}")
        } else {
            path.strip_prefix(r"\\?\").unwrap_or(&path).to_owned()
        };
        path.trim_end_matches('\\').to_lowercase()
    }
    #[cfg(windows)]
    {
        key(left) == key(right)
    }
    #[cfg(not(windows))]
    {
        Path::new(left) == Path::new(right)
    }
}

impl ClientShellState {
    pub(super) fn begin_workspace_open(&mut self, outcome: &mut ClientShellInput) {
        if !self.active_endpoint_id.is_local() || self.overlay.is_some() {
            return;
        }
        let Some(snapshot) = self.snapshot.as_deref() else {
            return;
        };
        let initial = snapshot
            .workspaces
            .iter()
            .find(|workspace| {
                Some(workspace.workspace_id.as_str()) == snapshot.focused_workspace_id.as_deref()
            })
            .map(|workspace| workspace.new_workspace_cwd.clone())
            .unwrap_or_default();
        #[cfg(windows)]
        {
            if self.workspace_folder.is_some() {
                return;
            }
            let folder = initial.clone();
            let title = tr("Choose a workspace folder", "选择工作区文件夹");
            let (send, result) = std::sync::mpsc::channel();
            if std::thread::Builder::new()
                .name("herdr-open-workspace".into())
                .spawn(move || {
                    let _ = send.send(pick_windows_path(&folder, title, true));
                })
                .is_ok()
            {
                self.workspace_folder = Some(FolderRequest {
                    boot_id: snapshot.boot_id.clone(),
                    result,
                });
                return;
            }
        }
        self.open_workspace_path_editor(&initial);
        outcome.repaint = true;
    }

    fn open_workspace_path_editor(&mut self, initial: &str) {
        self.overlay = Some(ClientShellOverlay::Rename(ClientRenameOverlay {
            title: tr(
                "open workspace: absolute folder path",
                "打开工作区：输入文件夹完整路径",
            ),
            input: TextEditor::new(initial, true),
            target: ClientRenameTarget::OpenWorkspace,
        }));
    }

    #[cfg(windows)]
    pub(crate) fn tick_workspace_open(&mut self, outcome: &mut ClientShellInput) {
        use std::sync::mpsc::TryRecvError;
        let Some(pending) = self.workspace_folder.as_ref() else {
            return;
        };
        let result = match pending.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Folder selector closed unexpectedly".into()),
        };
        let pending = self
            .workspace_folder
            .take()
            .expect("pending folder selector");
        if !self.active_endpoint_id.is_local()
            || self
                .snapshot
                .as_deref()
                .is_none_or(|s| s.boot_id != pending.boot_id)
        {
            return;
        }
        match result {
            Ok(Some(folder)) => self.open_workspace_folder(&folder, outcome),
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%error, "workspace folder selector failed");
                if self.overlay.is_none() {
                    self.open_workspace_path_editor("");
                    outcome.repaint = true;
                }
            }
        }
    }

    pub(super) fn open_workspace_folder(&mut self, folder: &str, outcome: &mut ClientShellInput) {
        if !self.active_endpoint_id.is_local() {
            return;
        }
        if !Path::new(folder).is_absolute() || folder.chars().any(char::is_control) {
            self.open_workspace_path_editor(folder);
            outcome.repaint = true;
            return;
        }
        let current = self.snapshot.as_deref().and_then(|snapshot| {
            snapshot
                .workspaces
                .iter()
                .filter(|workspace| {
                    snapshot
                        .panes
                        .iter()
                        .find(|pane| pane.workspace_id == workspace.workspace_id)
                        .and_then(|pane| pane.cwd.as_deref())
                        .is_some_and(|cwd| same_folder(folder, cwd))
                })
                .max_by_key(|workspace| workspace.focused)
        });
        if let Some(workspace) = current.filter(|_| self.routes_workspaces_to_acp()) {
            self.queue_workspace_main(
                workspace.workspace_id.clone(),
                Some(folder.into()),
                WorkspaceMain::Existing,
                outcome,
            );
            return;
        }
        let method = match current {
            Some(workspace) => Method::WorkspaceFocus(WorkspaceTarget {
                workspace_id: workspace.workspace_id.clone(),
            }),
            None => Method::WorkspaceCreate(WorkspaceCreateParams {
                source_workspace_id: None,
                cwd: Some(folder.into()),
                focus: true,
                label: None,
                env: Default::default(),
            }),
        };
        self.push_endpoint_method(method, outcome);
        outcome.repaint = true;
    }
}

#[cfg(windows)]
pub(super) fn pick_windows_path(initial: &str, title: &str, folder: bool) -> FolderResult {
    use windows::core::PCWSTR;
    use windows::Win32::{
        Foundation::HWND,
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        },
        UI::Shell::{
            FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName,
            FOS_DONTADDTORECENT, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
        },
    };
    use windows_sys::Win32::{
        System::Console::GetConsoleWindow, UI::WindowsAndMessaging::IsWindowVisible,
    };
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }
    let run = || -> windows::core::Result<Option<String>> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let _apartment = Apartment;
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetOptions({
                let options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_DONTADDTORECENT;
                if folder {
                    options | FOS_PICKFOLDERS
                } else {
                    options
                }
            })?;
            let title: Vec<_> = title.encode_utf16().chain(std::iter::once(0)).collect();
            dialog.SetTitle(PCWSTR(title.as_ptr()))?;
            if !initial.is_empty() && !initial.contains('\0') {
                let initial: Vec<_> = initial.encode_utf16().chain(std::iter::once(0)).collect();
                let selected: windows::core::Result<IShellItem> =
                    SHCreateItemFromParsingName(PCWSTR(initial.as_ptr()), None);
                if let Ok(selected) = selected {
                    let _ = dialog.SetFolder(&selected);
                }
            }
            let console = GetConsoleWindow();
            let owner = if !console.is_null() && IsWindowVisible(console) != 0 {
                Some(HWND(console))
            } else {
                None
            };
            match dialog.Show(owner) {
                Err(error) if error.code().0 as u32 == 0x800704c7 => return Ok(None),
                result => result?,
            }
            let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let selected = path.to_string();
            CoTaskMemFree(Some(path.0.cast()));
            selected.map(Some).map_err(Into::into)
        }
    };
    run().map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selected() -> (ClientShellState, &'static str, &'static str) {
        let (here, there) = if cfg!(windows) {
            (r"C:\Projects\Existing", r"D:\My Projects\New")
        } else {
            ("/projects/existing", "/my projects/new")
        };
        let mut state = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
        let mut snapshot = super::super::tests::snapshot();
        snapshot.panes[0].cwd = Some(here.into());
        state.set_snapshot(Box::new(snapshot));
        (state, here, there)
    }

    #[test]
    fn opening_existing_folder_focuses_instead_of_creating_a_duplicate() {
        let (mut state, here, _) = selected();
        let mut outcome = ClientShellInput::default();
        state.open_workspace_folder(here, &mut outcome);
        assert!(matches!(&outcome.actions[..],
            [ClientShellAction::Endpoint { request, .. }]
                if matches!(&request.method, Method::WorkspaceFocus(target)
                    if target.workspace_id == "ws_1")));
    }

    #[test]
    fn selected_folder_is_the_explicit_cwd_and_relative_path_is_not_launched() {
        let (mut state, _, there) = selected();
        let mut outcome = ClientShellInput::default();
        state.open_workspace_folder(there, &mut outcome);
        assert!(matches!(&outcome.actions[..],
            [ClientShellAction::Endpoint { request, .. }]
                if matches!(&request.method, Method::WorkspaceCreate(params)
                    if params.focus && params.cwd.as_deref() == Some(there)
                        && params.source_workspace_id.is_none())));
        let mut invalid = ClientShellInput::default();
        state.open_workspace_folder("relative/path", &mut invalid);
        assert!(invalid.actions.is_empty());
        assert!(matches!(state.overlay, Some(ClientShellOverlay::Rename(_))));
    }

    #[cfg(windows)]
    #[test]
    fn folder_picker_cancel_or_a_changed_server_cannot_create_a_workspace() {
        let (mut state, _, there) = selected();
        let boot_id = state.snapshot.as_ref().unwrap().boot_id.clone();
        for (boot_id, reply) in [(boot_id, None), ("old boot".into(), Some(there.into()))] {
            let (send, result) = std::sync::mpsc::channel();
            state.workspace_folder = Some(FolderRequest { boot_id, result });
            send.send(Ok(reply)).unwrap();
            let mut outcome = ClientShellInput::default();
            state.tick_workspace_open(&mut outcome);
            assert!(outcome.actions.is_empty());
            assert!(state.workspace_folder.is_none());
        }
        assert!(same_folder(
            r"\\?\C:\Projects\Existing\",
            "c:/projects/existing"
        ));
    }
}
