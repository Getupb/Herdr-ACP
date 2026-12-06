use std::borrow::Cow;

use crate::i18n::tr;

use crossterm::event::{KeyCode, KeyModifiers};

use crate::{
    config::{ActionKeybinds, IndexedKeybind, Keybinds},
    input::TerminalKey,
};

pub(crate) type KeybindHelpEntry = (String, Cow<'static, str>);
pub(crate) type KeybindHelpGroup = (&'static str, Vec<KeybindHelpEntry>);

/// The character a key types, for overlay shortcuts and text fields.
pub(crate) fn keybind_help_text_char(key: &TerminalKey) -> Option<char> {
    if !key.modifiers.difference(KeyModifiers::SHIFT).is_empty() {
        return None;
    }
    // Text the host says the key produced is authoritative: kitty hosts may
    // report Shift+/ as `/` with text `?` and no shifted alternate.
    if let Some(text) = key.generated_text.as_deref() {
        let mut chars = text.chars();
        if let (Some(character), None) = (chars.next(), chars.next()) {
            if !character.is_control() {
                return Some(character);
            }
        }
    }
    if let Some(character) = key.shifted_codepoint.and_then(char::from_u32) {
        return Some(character);
    }
    let KeyCode::Char(character) = key.code else {
        return None;
    };
    Some(character)
}

fn entry(key: impl Into<String>, label: &'static str) -> KeybindHelpEntry {
    (key.into(), Cow::Borrowed(label))
}

fn binding_label(bindings: &ActionKeybinds) -> String {
    bindings
        .label()
        .unwrap_or_else(|| tr("unset", "未设置").to_owned())
}

fn indexed_label(bindings: &[IndexedKeybind]) -> String {
    if bindings.is_empty() {
        return tr("unset", "未设置").to_owned();
    }
    let mut parts = Vec::new();
    let mut index = 0;
    while index < bindings.len() {
        if let Some(prefix) = indexed_range_prefix(&bindings[index..]) {
            parts.push(format!("{prefix}1..9"));
            index += 9;
        } else {
            parts.push(bindings[index].label.clone());
            index += 1;
        }
    }
    parts.join(" / ")
}

fn indexed_range_prefix(bindings: &[IndexedKeybind]) -> Option<&str> {
    let run = bindings.get(..9)?;
    let prefix = run[0].label.strip_suffix('1')?;
    for (offset, binding) in run.iter().enumerate() {
        let digit = char::from(b'1' + offset as u8);
        if binding.label.strip_suffix(digit) != Some(prefix) {
            return None;
        }
    }
    Some(prefix)
}

pub(crate) fn keybind_help_groups(
    keybinds: &Keybinds,
    prefixes: &[crate::config::KeyCombo],
) -> Vec<KeybindHelpGroup> {
    let mut groups = vec![
        (
            tr("global", "全局"),
            vec![
                entry(
                    crate::config::format_prefix_combos(prefixes),
                    tr("prefix mode", "前缀模式"),
                ),
                entry(binding_label(&keybinds.help), tr("keybinds", "快捷键")),
                entry(binding_label(&keybinds.settings), tr("settings", "设置")),
                entry(binding_label(&keybinds.detach), tr("detach", "分离会话")),
                entry(
                    binding_label(&keybinds.reload_config),
                    tr("reload config", "重新加载配置"),
                ),
                entry(
                    binding_label(&keybinds.open_notification_target),
                    tr("open notification target", "打开通知对应的窗格"),
                ),
            ],
        ),
        (
            tr("navigation", "导航"),
            vec![
                entry("esc", tr("back", "返回")),
                entry(
                    format!(
                        "{} / {}",
                        binding_label(&keybinds.navigate.workspace_up),
                        binding_label(&keybinds.navigate.workspace_down)
                    ),
                    tr("workspace list", "工作区列表"),
                ),
                entry(
                    format!(
                        "{} / {} / {} / {} / left / right",
                        binding_label(&keybinds.navigate.pane_left),
                        binding_label(&keybinds.navigate.pane_down),
                        binding_label(&keybinds.navigate.pane_up),
                        binding_label(&keybinds.navigate.pane_right)
                    ),
                    tr("move focus", "移动焦点"),
                ),
                entry("tab / shift+tab", tr("cycle pane", "循环切换窗格")),
                entry("enter", tr("open workspace", "打开工作区")),
                entry("1..9", tr("switch workspace", "切换工作区")),
            ],
        ),
        (
            tr("workspaces / tabs", "工作区 / 标签页"),
            vec![
                entry(
                    binding_label(&keybinds.workspace_picker),
                    tr("workspace navigation", "工作区导航"),
                ),
                entry(
                    binding_label(&keybinds.goto),
                    tr("session navigator", "会话导航"),
                ),
                entry(
                    binding_label(&keybinds.new_workspace),
                    tr("new workspace", "新建工作区"),
                ),
                entry(
                    binding_label(&keybinds.new_worktree),
                    tr("new worktree", "新建工作树"),
                ),
                entry(
                    binding_label(&keybinds.open_worktree),
                    tr("open worktree", "打开工作树"),
                ),
                entry(
                    binding_label(&keybinds.remove_worktree),
                    tr("delete worktree checkout", "删除工作树检出目录"),
                ),
                entry(
                    binding_label(&keybinds.rename_workspace),
                    tr("rename workspace", "重命名工作区"),
                ),
                entry(
                    binding_label(&keybinds.close_workspace),
                    tr("close workspace", "关闭工作区"),
                ),
                entry(
                    binding_label(&keybinds.previous_workspace),
                    tr("previous workspace", "上一个工作区"),
                ),
                entry(
                    binding_label(&keybinds.next_workspace),
                    tr("next workspace", "下一个工作区"),
                ),
                entry(
                    indexed_label(&keybinds.switch_workspace),
                    tr("switch workspace 1-9", "切换到工作区 1–9"),
                ),
                entry(
                    binding_label(&keybinds.previous_agent),
                    tr("previous agent", "上一个 Agent"),
                ),
                entry(
                    binding_label(&keybinds.next_agent),
                    tr("next agent", "下一个 Agent"),
                ),
                entry(
                    indexed_label(&keybinds.focus_agent),
                    tr("focus agent 1-9", "聚焦 Agent 1–9"),
                ),
                entry(
                    binding_label(&keybinds.new_tab),
                    tr("new tab", "新建标签页"),
                ),
                entry(
                    binding_label(&keybinds.rename_tab),
                    tr("rename tab", "重命名标签页"),
                ),
                entry(
                    binding_label(&keybinds.previous_tab),
                    tr("previous tab", "上一个标签页"),
                ),
                entry(
                    binding_label(&keybinds.next_tab),
                    tr("next tab", "下一个标签页"),
                ),
                entry(
                    binding_label(&keybinds.move_tab_previous),
                    tr("move tab left", "向左移动标签页"),
                ),
                entry(
                    binding_label(&keybinds.move_tab_next),
                    tr("move tab right", "向右移动标签页"),
                ),
                entry(
                    indexed_label(&keybinds.switch_tab),
                    tr("switch tab 1-9", "切换到标签页 1–9"),
                ),
                entry(
                    binding_label(&keybinds.close_tab),
                    tr("close tab", "关闭标签页"),
                ),
            ],
        ),
        (
            tr("panes", "窗格"),
            vec![
                entry(
                    binding_label(&keybinds.split_vertical),
                    tr("split vertical", "垂直分割"),
                ),
                entry(
                    binding_label(&keybinds.split_horizontal),
                    tr("split horizontal", "水平分割"),
                ),
                entry(
                    binding_label(&keybinds.close_pane),
                    tr("close pane", "关闭窗格"),
                ),
                entry(
                    binding_label(&keybinds.rename_pane),
                    tr("rename pane", "重命名窗格"),
                ),
                entry(
                    binding_label(&keybinds.edit_scrollback),
                    tr("edit scrollback", "编辑终端历史"),
                ),
                entry(
                    binding_label(&keybinds.clear_pane),
                    tr("clear pane", "清空窗格"),
                ),
                entry(
                    binding_label(&keybinds.copy_mode),
                    tr("copy mode", "复制模式"),
                ),
                entry(binding_label(&keybinds.zoom), tr("zoom pane", "最大化窗格")),
                entry(
                    binding_label(&keybinds.resize_mode),
                    tr("resize mode", "调整大小模式"),
                ),
                entry(
                    binding_label(&keybinds.resize_pane_left),
                    tr("resize pane left", "向左调整窗格"),
                ),
                entry(
                    binding_label(&keybinds.resize_pane_down),
                    tr("resize pane down", "向下调整窗格"),
                ),
                entry(
                    binding_label(&keybinds.resize_pane_up),
                    tr("resize pane up", "向上调整窗格"),
                ),
                entry(
                    binding_label(&keybinds.resize_pane_right),
                    tr("resize pane right", "向右调整窗格"),
                ),
                entry(
                    binding_label(&keybinds.toggle_sidebar),
                    tr("toggle sidebar", "显示或隐藏侧栏"),
                ),
                entry(
                    binding_label(&keybinds.focus_pane_left),
                    tr("focus pane left", "聚焦左侧窗格"),
                ),
                entry(
                    binding_label(&keybinds.focus_pane_down),
                    tr("focus pane down", "聚焦下方窗格"),
                ),
                entry(
                    binding_label(&keybinds.focus_pane_up),
                    tr("focus pane up", "聚焦上方窗格"),
                ),
                entry(
                    binding_label(&keybinds.focus_pane_right),
                    tr("focus pane right", "聚焦右侧窗格"),
                ),
                entry(
                    binding_label(&keybinds.cycle_pane_next),
                    tr("cycle pane next", "切换到下一个窗格"),
                ),
                entry(
                    binding_label(&keybinds.cycle_pane_previous),
                    tr("cycle pane previous", "切换到上一个窗格"),
                ),
                entry(
                    binding_label(&keybinds.last_pane),
                    tr("last pane", "切回上次使用的窗格"),
                ),
            ],
        ),
    ];

    if !keybinds.custom_commands.is_empty() {
        groups.push((
            tr("custom", "自定义"),
            keybinds
                .custom_commands
                .iter()
                .map(|binding| {
                    (
                        binding.label.clone(),
                        binding
                            .description
                            .clone()
                            .map(Cow::Owned)
                            .unwrap_or(Cow::Borrowed(tr("custom command", "自定义命令"))),
                    )
                })
                .collect(),
        ));
    }
    groups
}

pub(crate) fn filter_keybind_help_groups(
    groups: Vec<KeybindHelpGroup>,
    query: &str,
) -> Vec<KeybindHelpGroup> {
    if query.is_empty() {
        return groups;
    }
    let query = query.to_lowercase();
    groups
        .into_iter()
        .filter_map(|(group, entries)| {
            let entries = entries
                .into_iter()
                .filter(|(key, label)| {
                    key.to_lowercase().contains(&query) || label.to_lowercase().contains(&query)
                })
                .collect::<Vec<_>>();
            (!entries.is_empty()).then_some((group, entries))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn groups() -> Vec<KeybindHelpGroup> {
        vec![
            (
                "workspaces / tabs",
                vec![entry("w", "workspace navigation"), entry("c", "new tab")],
            ),
            (
                "panes",
                vec![entry("v", "split vertical"), entry("x", "close pane")],
            ),
        ]
    }

    #[test]
    fn text_char_prefers_generated_text_then_alternate_then_code() {
        let parse = |bytes: &str| {
            crate::input::parse_terminal_key_sequence(bytes)
                .unwrap_or_else(|| panic!("{bytes:?} parses"))
        };
        for (bytes, want) in [
            // Shift+/ typing `?` with no shifted alternate.
            ("\x1b[47;2;63u", Some('?')),
            ("\x1b[47u", Some('/')),
            ("/", Some('/')),
            // Portuguese Shift+7: alternate and text agree.
            ("\x1b[55:47;2;47u", Some('/')),
            ("\x1b[55:47;2u", Some('/')),
            ("\x1b[55;2u", Some('7')),
            ("\x1b[47;5u", None),
            ("\x1b[47;3u", None),
        ] {
            assert_eq!(keybind_help_text_char(&parse(bytes)), want, "{bytes:?}");
        }
    }

    #[test]
    fn filter_matches_labels_and_shortcuts_case_insensitively() {
        let filtered = filter_keybind_help_groups(groups(), "WoRk");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].1[0].1, "workspace navigation");

        let filtered = filter_keybind_help_groups(groups(), "x");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].1[0].1, "close pane");
        assert!(filter_keybind_help_groups(groups(), "panes").is_empty());
    }

    #[test]
    fn help_lists_every_configured_prefix() {
        let groups = keybind_help_groups(
            &Keybinds::default(),
            &[
                (KeyCode::Char(' '), KeyModifiers::CONTROL),
                (KeyCode::Char('s'), KeyModifiers::CONTROL),
            ],
        );
        let global = &groups[0].1;
        assert_eq!(global[0].0, "ctrl+space / ctrl+s");
        assert_eq!(global[0].1, "prefix mode");
    }
}
