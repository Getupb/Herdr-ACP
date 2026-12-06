use super::appearance_image::{self, Wallpaper};
use super::prompt_theme::{PROMPT_LIMIT, PromptTheme};
use super::render::{display_width, put_text};
use super::text_editor::{self, TextEditor};
use super::*;
use crate::i18n::tr;
use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::style::Color;
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::mpsc};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct Appearance {
    pub(super) wallpaper: Option<Wallpaper>,
    #[serde(skip_serializing_if = "Option::is_none")]
    wallpaper_opacity: Option<u8>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) themes: Vec<PromptTheme>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) hidden_presets: Vec<String>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(super) preset_names: std::collections::BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) active_theme: Option<String>,
}

impl Appearance {
    fn opacity(&self) -> u8 {
        self.wallpaper_opacity.unwrap_or(3).clamp(1, 9)
    }

    pub(super) fn theme(&self, id: &str) -> Option<&PromptTheme> {
        self.themes
            .iter()
            .find(|theme| theme.id == id && theme.published)
    }

    pub(super) fn active(&self) -> Option<&PromptTheme> {
        self.theme(self.active_theme.as_deref()?)
    }

    pub(super) fn load(path: &Path) -> Self {
        Self::load_saved(path).unwrap_or_default()
    }

    pub(super) fn load_saved(path: &Path) -> Option<Self> {
        std::fs::File::open(path).ok().and_then(|f| {
            use std::io::Read;
            let mut data = Vec::new();
            f.take(196_609).read_to_end(&mut data).ok()?;
            if data.len() > 196_608 {
                return None;
            }
            let mut prefs = serde_json::from_slice::<Self>(&data).ok()?;
            if prefs
                .wallpaper
                .as_ref()
                .is_some_and(|wallpaper| !wallpaper.is_valid())
            {
                prefs.wallpaper = None;
            }
            Some(prefs)
        })
    }
    pub(super) fn save(&self, path: &Path) -> Result<(), String> {
        let encoded = serde_json::to_vec_pretty(self).map_err(|err| err.to_string())?;
        if encoded.len() > 196_608 {
            return Err(tr(
                "The theme library is too large to save.",
                "主题库数据过大，未改动原有配置。",
            )
            .into());
        }
        super::preferences::store(path, self)
    }
    pub(super) fn paint_pane(&self, frame: &mut FrameData, area: Rect, palette: &Palette) {
        let Some(image) = self.wallpaper.as_ref().filter(|_| !area.is_empty()) else {
            return;
        };
        let reset = crate::protocol::color_to_u32(Color::Reset);
        let fallback = match palette.panel_bg {
            Color::Rgb(r, g, b) => (r, g, b),
            _ if palette.has_light_background() => (235, 239, 248),
            _ => (21, 26, 37),
        };
        let alpha = u16::from(self.opacity());
        static LINEAR: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
        let linear = LINEAR.get_or_init(|| {
            std::array::from_fn(|i| {
                let channel = i as f32 / 255.0;
                if channel <= 0.04045 {
                    channel / 12.92
                } else {
                    ((channel + 0.055) / 1.055).powf(2.4)
                }
            })
        });
        for row in 0..area.height {
            for col in 0..area.width {
                let idx = usize::from(area.y + row) * usize::from(frame.width)
                    + usize::from(area.x + col);
                let Some(cell) = frame.cells.get_mut(idx) else {
                    continue;
                };
                if cell.bg != reset {
                    continue;
                }
                let (r, g, b) = image.sample(col, row, area.width, area.height);
                let mix = |base: u8, px: u8| {
                    ((u16::from(base) * (10 - alpha) + u16::from(px) * alpha) / 10) as u8
                };
                let (r, g, b) = (mix(fallback.0, r), mix(fallback.1, g), mix(fallback.2, b));
                cell.bg = crate::protocol::color_to_u32(Color::Rgb(r, g, b));
                if cell.fg == reset {
                    let luma = linear[r as usize] * 0.2126
                        + linear[g as usize] * 0.7152
                        + linear[b as usize] * 0.0722;
                    let ink = if luma >= 0.179 {
                        Color::Black
                    } else {
                        Color::White
                    };
                    cell.fg = crate::protocol::color_to_u32(ink);
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Page {
    #[default]
    Presets,
    Custom,
}

impl Page {
    const ALL: [Self; 2] = [Self::Presets, Self::Custom];

    fn label(self) -> &'static str {
        match self {
            Self::Presets => tr("Presets", "预设"),
            Self::Custom => tr("Custom", "自定义"),
        }
    }

    fn shortcut(self) -> char {
        match self {
            Self::Presets => '1',
            Self::Custom => '2',
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Editor {
    pub(super) page: Page,
    selected: usize,
    message: Option<String>,
    pending: Option<mpsc::Receiver<Result<Option<Wallpaper>, String>>>,
    pub(super) prompt: Option<TextEditor>,
    rename_target: Option<String>,
}

impl Editor {
    pub(super) fn cancel_prompt(&mut self) -> bool {
        let was_editing = self.prompt.take().is_some();
        self.rename_target = None;
        if was_editing {
            self.message = None;
        }
        was_editing
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Action {
    Page(Page),
    Import,
    Clear,
    CreatePrompt,
    RenamePreset,
    RemovePreset,
    SelectOpacity,
    Opacity(i8),
}

pub(super) fn draw_page_tabs(
    b: &mut Buffer,
    area: Rect,
    editor: &Editor,
    palette: &Palette,
    hits: &mut Vec<(Rect, Action)>,
) {
    let mut x = area.x;
    for page in Page::ALL {
        let label = format!(" {} {} ", page.shortcut(), page.label());
        let w = display_width(&label).min(area.right().saturating_sub(x));
        if w == 0 {
            break;
        }
        let rect = Rect::new(x, area.y, w, 1);
        put_text(
            b,
            x,
            area.y,
            w,
            &label,
            if editor.page == page {
                Style::default()
                    .fg(palette.accent_foreground())
                    .bg(palette.accent)
            } else {
                Style::default().fg(palette.text).bg(palette.panel_bg)
            },
        );
        hits.push((rect, Action::Page(page)));
        x = x.saturating_add(w + 1);
    }
}

pub(super) fn draw(
    buffer: &mut Buffer,
    area: Rect,
    editor: &Editor,
    prefs: &Appearance,
    palette: &Palette,
    hits: &mut Vec<(Rect, Action)>,
) -> Option<crate::protocol::CursorState> {
    let style = Style::default().fg(palette.text).bg(palette.panel_bg);
    let hint = style.fg(palette.overlay1);
    if let Some(prompt) = &editor.prompt {
        if area.height == 0 {
            return None;
        }
        put_text(
            buffer,
            area.x,
            area.y,
            area.width,
            if editor.rename_target.is_some() {
                tr("Rename theme preset", "重命名主题预设")
            } else {
                tr("Describe the background and accents", "描述背景和点缀色")
            },
            style,
        );
        if area.height < 2 {
            return None;
        }
        if area.height > 2 {
            put_text(
                buffer,
                area.x,
                area.y + 2,
                area.width,
                editor
                    .message
                    .as_deref()
                    .unwrap_or(if editor.rename_target.is_some() {
                        tr("Enter a name for the preset.", "输入预设的新名称。")
                    } else {
                        tr("Example: navy with gold", "例如：深蓝底，金色点缀")
                    }),
                hint,
            );
        }
        return text_editor::render(
            buffer,
            Rect::new(area.x, area.y + 1, area.width, 1),
            prompt,
            style.bg(palette.surface0),
        )
        .map(|mut cursor| {
            cursor.shape = 6; // Stable insertion bar, not an opaque block over CJK text.
            cursor
        });
    }
    let active = style
        .fg(palette.accent_foreground())
        .bg(palette.accent)
        .add_modifier(Modifier::BOLD);
    let fixed = [
        (
            tr(" Upload background image", " 上传背景图"),
            Action::Import,
        ),
        (tr(" Remove background image", " 移除背景图"), Action::Clear),
    ];
    let show_info = area.height > 3;
    let visible = usize::from(area.height.saturating_sub(u16::from(show_info)));
    let total = fixed.len() + 1;
    let scroll = editor
        .selected
        .min(total.saturating_sub(1))
        .saturating_sub(visible.saturating_sub(1));
    for index in scroll..total.min(scroll + visible) {
        let row = Rect::new(area.x, area.y + (index - scroll) as u16, area.width, 1);
        let row_style = if index == editor.selected {
            active
        } else {
            style
        };
        buffer.set_style(row, row_style);
        if let Some((label, action)) = fixed.get(index) {
            put_text(buffer, row.x, row.y, row.width, label, row_style);
            hits.push((row, *action));
        } else {
            let label = format!(
                " {} 0.{}",
                tr("Image opacity", "背景图透明度"),
                prefs.opacity()
            );
            let width = display_width(&label);
            put_text(
                buffer,
                row.x,
                row.y,
                row.width.saturating_sub(8),
                &label,
                row_style,
            );
            if row.width >= 8 {
                let x = (row.x + width + 1).min(row.right() - 7);
                for (offset, text, step) in [(0, "[-]", -1), (4, "[+]", 1)] {
                    let button = Rect::new(x + offset, row.y, 3, 1);
                    put_text(buffer, button.x, button.y, button.width, text, row_style);
                    hits.push((button, Action::Opacity(step)));
                }
            }
            // The adjustment buttons take precedence over the row click.
            hits.push((row, Action::SelectOpacity));
        }
    }
    if show_info {
        let info = editor
            .message
            .as_deref()
            .unwrap_or(if editor.pending.is_some() {
                tr("Choosing a local image…", "正在选择本地图片…")
            } else {
                prefs
                    .wallpaper
                    .as_ref()
                    .map(|image| image.basename.as_str())
                    .unwrap_or(tr("No background image", "未设置背景图"))
            });
        put_text(buffer, area.x, area.bottom() - 1, area.width, info, hint);
    }
    None
}

impl ClientShellState {
    pub(super) fn appearance_action(&mut self, action: Action, outcome: &mut ClientShellInput) {
        let Some(ClientShellOverlay::Settings(settings)) = &mut self.overlay else {
            return;
        };
        if settings.section != ClientSettingsSection::Theme {
            return;
        }
        let editor = &mut settings.appearance_editor;
        match action {
            Action::Page(page) => {
                editor.page = page;
                editor.selected = 0;
                editor.message = None;
                editor.cancel_prompt();
                if page == Page::Custom {
                    // A keyboard preview is not a committed preset.
                    settings.theme_preview = None;
                    self.refresh_host_palette();
                }
            }
            Action::Import if editor.page == Page::Custom && editor.pending.is_none() => {
                editor.selected = 0;
                editor.message = None;
                let (tx, rx) = mpsc::channel();
                match std::thread::Builder::new()
                    .name("herdr-background-picker".into())
                    .spawn(move || {
                        let _ = tx.send(appearance_image::pick_image());
                    }) {
                    Ok(_) => editor.pending = Some(rx),
                    Err(error) => editor.message = Some(error.to_string()),
                }
            }
            Action::Clear if editor.page == Page::Custom && editor.pending.is_none() => {
                editor.selected = 1;
                if self.config.appearance.wallpaper.is_some() {
                    self.save_wallpaper(None);
                }
            }
            Action::CreatePrompt if editor.page == Page::Presets => {
                editor.rename_target = None;
                editor.message = None;
                editor.prompt = Some(TextEditor::default());
            }
            Action::RenamePreset if editor.page == Page::Presets => {
                let choices = super::settings::theme_choices(&settings.appearance);
                if let Some(&id) = choices.get(settings.selected) {
                    let display = super::settings::theme_label(id, &settings.appearance);
                    editor.rename_target = Some(id.to_owned());
                    editor.message = None;
                    editor.prompt = Some(TextEditor::new(&display, true));
                }
            }
            Action::SelectOpacity if editor.page == Page::Custom => {
                editor.selected = 2;
            }
            Action::Opacity(step) if editor.page == Page::Custom => {
                editor.selected = 2;
                let mut prefs = self.config.appearance.clone();
                let new = (prefs.opacity() as i8 + step).clamp(1, 9) as u8;
                if new != prefs.opacity() {
                    prefs.wallpaper_opacity = Some(new);
                    self.save_theme_preferences(prefs, outcome);
                }
            }
            Action::RemovePreset if editor.page == Page::Presets => {
                self.remove_theme_preset(outcome);
            }
            _ => {}
        }
        outcome.repaint = true;
    }

    fn theme_feedback(&mut self, message: impl Into<String>) {
        if let Some(ClientShellOverlay::Settings(settings)) = &mut self.overlay {
            settings.appearance_editor.message = Some(message.into());
        }
    }

    pub(super) fn save_theme_preferences(
        &mut self,
        prefs: Appearance,
        outcome: &mut ClientShellInput,
    ) -> bool {
        if let Err(err) = prefs.save(
            &self
                .config
                .local_config_path
                .with_file_name("appearance.json"),
        ) {
            self.theme_feedback(err.clone());
            self.set_endpoint_error(err);
            outcome.repaint = true;
            return false;
        }
        self.config.appearance = prefs.clone();
        if let Some(ClientShellOverlay::Settings(settings)) = &mut self.overlay {
            settings.appearance = prefs;
            settings.theme_preview = None;
            let count = super::settings::theme_choices(&settings.appearance).len();
            settings.selected = settings.selected.min(count.saturating_sub(1));
        }
        self.refresh_host_palette();
        outcome.repaint = true;
        true
    }

    fn remove_theme_preset(&mut self, outcome: &mut ClientShellInput) {
        let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_ref() else {
            return;
        };
        let mut prefs = self.config.appearance.clone();
        let choices = super::settings::theme_choices(&prefs);
        let Some(&name) = choices.get(settings.selected) else {
            return;
        };
        if super::settings::is_protected_theme_preset(name) {
            return;
        }
        let name = name.to_owned();
        if let Some(theme) = prefs.themes.iter_mut().find(|t| t.id == name) {
            theme.published = false;
            if prefs.active_theme.as_deref() == Some(name.as_str()) {
                prefs.active_theme = None;
            }
        } else {
            prefs.hidden_presets.push(name);
        }
        if self.save_theme_preferences(prefs, outcome) {
            self.theme_feedback(tr("Removed from presets", "已移出预设"));
        }
    }

    pub(super) fn submit_appearance_prompt(&mut self, outcome: &mut ClientShellInput) -> bool {
        let Some(ClientShellOverlay::Settings(settings)) = &self.overlay else {
            return false;
        };
        let Some(editor) = &settings.appearance_editor.prompt else {
            return false;
        };
        let input = editor.as_str().to_owned();
        if let Some(id) = settings.appearance_editor.rename_target.clone() {
            let name = input.trim();
            if name.is_empty() || name.chars().count() > 48 {
                self.theme_feedback(tr(
                    "Use a name with 1–48 characters.",
                    "名称需要 1–48 个字符。",
                ));
            } else {
                let mut prefs = self.config.appearance.clone();
                prefs.preset_names.insert(id, name.to_owned());
                if self.save_theme_preferences(prefs, outcome) {
                    if let Some(ClientShellOverlay::Settings(settings)) = &mut self.overlay {
                        settings.appearance_editor.cancel_prompt();
                    }
                    self.theme_feedback(tr("Preset renamed", "预设已重命名"));
                }
            }
        } else {
            self.create_prompt_theme(&input, outcome);
        }
        outcome.repaint = true;
        true
    }

    fn create_prompt_theme(&mut self, prompt: &str, outcome: &mut ClientShellInput) {
        let mut prefs = self.config.appearance.clone();
        let id = (1..)
            .map(|n| format!("prompt-{n}"))
            .find(|id| prefs.themes.iter().all(|theme| &theme.id != id))
            .unwrap();
        match PromptTheme::create(id, prompt) {
            Ok(mut theme) => {
                theme.published = true;
                prefs.themes.push(theme);
                let selected = super::settings::theme_choices(&prefs)
                    .len()
                    .saturating_sub(1);
                if self.save_theme_preferences(prefs, outcome) {
                    if let Some(ClientShellOverlay::Settings(settings)) = &mut self.overlay {
                        settings.appearance_editor.cancel_prompt();
                        settings.appearance_editor.page = Page::Presets;
                        settings.selected = selected;
                    }
                    self.theme_feedback(tr("Added to presets", "已加入预设"));
                }
            }
            Err(message) => self.theme_feedback(message),
        }
    }

    pub(super) fn insert_appearance_text(&mut self, text: &str) -> bool {
        let Some(ClientShellOverlay::Settings(settings)) = &mut self.overlay else {
            return false;
        };
        let Some(prompt) = settings.appearance_editor.prompt.as_mut() else {
            return false;
        };
        let remaining = PROMPT_LIMIT.saturating_sub(prompt.chars().count());
        let bounded: String = text.chars().take(remaining).collect();
        prompt.insert(&bounded);
        true
    }

    fn save_wallpaper(&mut self, wallpaper: Option<Wallpaper>) {
        let mut prefs = self.config.appearance.clone();
        prefs.wallpaper = wallpaper;
        let message = match prefs.save(
            &self
                .config
                .local_config_path
                .with_file_name("appearance.json"),
        ) {
            Ok(()) => {
                self.config.appearance = prefs.clone();
                if let Some(ClientShellOverlay::Settings(settings)) = &mut self.overlay {
                    settings.appearance = prefs;
                }
                tr("Saved", "已保存").into()
            }
            Err(error) => error,
        };
        if let Some(ClientShellOverlay::Settings(settings)) = &mut self.overlay {
            settings.appearance_editor.message = Some(message);
        }
    }

    pub(crate) fn tick_appearance(&mut self) -> bool {
        let Some(ClientShellOverlay::Settings(settings)) = &mut self.overlay else {
            return false;
        };
        let editor = &mut settings.appearance_editor;
        let Some(pending) = editor.pending.as_ref() else {
            return false;
        };
        let result = match pending.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err(tr("Image selector stopped", "图片选择器已退出").into())
            }
        };
        editor.pending = None;
        match result {
            Ok(Some(image)) => self.save_wallpaper(Some(image)),
            Ok(None) => {}
            Err(err) => editor.message = Some(err),
        }
        true
    }

    pub(super) fn scroll_appearance(&mut self, delta: isize) -> bool {
        let Some(ClientShellOverlay::Settings(settings)) = &mut self.overlay else {
            return false;
        };
        let editor = &mut settings.appearance_editor;
        if settings.section != ClientSettingsSection::Theme || editor.page != Page::Custom {
            return false;
        }
        if editor.prompt.is_none() {
            editor.selected = (editor.selected as isize + delta).clamp(0, 2) as usize;
        }
        true
    }

    pub(super) fn route_appearance_key(
        &mut self,
        key: &crate::input::TerminalKey,
        code: KeyCode,
        modifiers: KeyModifiers,
        outcome: &mut ClientShellInput,
    ) -> bool {
        let Some(ClientShellOverlay::Settings(settings)) = &mut self.overlay else {
            return false;
        };
        if settings.section != ClientSettingsSection::Theme {
            return false;
        }
        let editor = &mut settings.appearance_editor;
        if let Some(prompt) = &mut editor.prompt {
            match code {
                KeyCode::Esc if modifiers.is_empty() => {
                    editor.cancel_prompt();
                }
                KeyCode::Enter if modifiers.is_empty() => {
                    self.submit_appearance_prompt(outcome);
                }
                _ => {
                    let before = prompt.clone();
                    let _ = prompt.handle_key(key);
                    if prompt.chars().count() > PROMPT_LIMIT {
                        *prompt = before;
                    }
                }
            }
            outcome.repaint = true;
            return true;
        }
        if !modifiers.is_empty() {
            return false;
        }
        let action = match code {
            KeyCode::Char('1') => Action::Page(Page::Presets),
            KeyCode::Char('2') => Action::Page(Page::Custom),
            KeyCode::Char('g') if editor.page == Page::Presets => Action::CreatePrompt,
            KeyCode::Char('r') if editor.page == Page::Presets => Action::RenamePreset,
            KeyCode::Delete if editor.page == Page::Presets => Action::RemovePreset,
            _ if editor.page == Page::Presets => return false,
            KeyCode::Left | KeyCode::Char('-') if editor.selected == 2 => Action::Opacity(-1),
            KeyCode::Right | KeyCode::Char('=' | '+') if editor.selected == 2 => Action::Opacity(1),
            KeyCode::Up | KeyCode::Char('k') => {
                self.scroll_appearance(-1);
                outcome.repaint = true;
                return true;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.scroll_appearance(1);
                outcome.repaint = true;
                return true;
            }
            KeyCode::Enter | KeyCode::Char(' ') => match editor.selected {
                0 => Action::Import,
                1 => Action::Clear,
                2 => Action::Opacity(1),
                _ => return false,
            },
            _ => return false,
        };
        self.appearance_action(action, outcome);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_page_keeps_background_actions() {
        assert_eq!(Page::ALL, [Page::Presets, Page::Custom]);
        let area = Rect::new(0, 0, 40, 12);
        let mut buffer = Buffer::empty(area);
        let mut hits = Vec::new();
        let palette = Palette::terminal_dark();
        draw(
            &mut buffer,
            area,
            &Editor::default(),
            &Appearance::default(),
            &palette,
            &mut hits,
        );
        assert_eq!(hits.len(), 5);
        assert!(matches!(hits.last().unwrap().1, Action::SelectOpacity));
        assert!(matches!(hits[0].1, Action::Import));
        assert!(matches!(hits[1].1, Action::Clear));
    }

    #[test]
    fn old_color_and_font_settings_are_not_loaded_or_saved() {
        let old = serde_json::json!({"colors":{"pane_bg":"#00AA44"},"font_size":20,"output_colors":{"pdf":"#FF0000"},"wallpaper":null});
        let prefs: Appearance = serde_json::from_value(old).unwrap();
        assert_eq!(
            serde_json::to_value(prefs).unwrap(),
            serde_json::json!({"wallpaper":null})
        );
    }

    #[test]
    fn prompt_theme_is_named_and_added_to_presets_without_auto_applying() {
        let tmp = std::env::temp_dir().join(format!(
            "herdr-prompt-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&tmp).unwrap();
        let mut config = ClientShellConfig::from_config(&crate::config::Config::default());
        config.local_config_path = tmp.join("config.toml");
        let mut state = ClientShellState::new(config);
        let mut input = ClientShellInput::default();
        state.open_settings_overlay();
        state.appearance_action(Action::Page(Page::Custom), &mut input);
        state.create_prompt_theme("深蓝底，金色点缀", &mut input);
        let prefs = &state.config.appearance;
        assert_eq!(prefs.themes.len(), 1);
        assert!(prefs.themes[0].published);
        assert!(prefs.active_theme.is_none());
        assert_eq!(super::super::settings::theme_choices(prefs).len(), 10);
        let id = prefs.themes[0].id.clone();
        assert_eq!(
            super::super::settings::theme_label(&id, prefs),
            "深蓝底，金色点缀"
        );
        assert!(
            matches!(&state.overlay, Some(ClientShellOverlay::Settings(settings))
            if settings.appearance_editor.page == Page::Presets && settings.selected == 9)
        );
        state.select_settings_choice(9);
        state.commit_preset_choice(false, &mut input);
        assert_eq!(
            state.config.appearance.active_theme.as_deref(),
            Some(id.as_str())
        );
        assert_eq!(state.config.palette.panel_bg, Color::Rgb(1, 36, 86));
        state.appearance_action(Action::RemovePreset, &mut input);
        assert!(state.config.appearance.active_theme.is_none());
        state.select_settings_choice(0);
        let before = super::super::settings::theme_choices(&state.config.appearance)[0].to_owned();
        state.appearance_action(Action::RenamePreset, &mut input);
        assert!(state.insert_appearance_text("极夜"));
        assert!(state.submit_appearance_prompt(&mut input));
        let saved = Appearance::load(&tmp.join("appearance.json"));
        assert_eq!(super::super::settings::theme_choices(&saved)[0], before);
        assert_eq!(super::super::settings::theme_label(&before, &saved), "极夜");
        state.appearance_action(Action::RemovePreset, &mut input);
        let saved = Appearance::load(&tmp.join("appearance.json"));
        assert!(!saved.hidden_presets.contains(&before));
        assert_eq!(super::super::settings::theme_choices(&saved)[0], before);
        state.select_settings_choice(3);
        state.appearance_action(Action::RemovePreset, &mut input);
        let saved = Appearance::load(&tmp.join("appearance.json"));
        assert!(
            saved
                .hidden_presets
                .contains(&"strawberry-impression".to_owned())
        );
        assert_eq!(saved.themes.len(), 1);
        assert!(!saved.themes[0].published);
        std::fs::remove_file(tmp.join("appearance.json")).unwrap();
        std::fs::remove_dir(&tmp).unwrap();
    }

    #[test]
    fn wallpaper_opacity_is_clamped_and_changes_pane_pixels() {
        let wallpaper =
            serde_json::json!({"basename":"white.png","width":1,"height":1,"rgb":"////"});
        let pane = Rect::new(0, 0, 2, 2);
        let palette = Palette::from_name("terminal-blue").unwrap();
        for (stored, level, expected) in [
            (0, 1, Color::Rgb(26, 57, 102)),
            (99, 9, Color::Rgb(229, 233, 238)),
        ] {
            let data = serde_json::json!({"wallpaper":wallpaper,"wallpaper_opacity":stored});
            let prefs: Appearance = serde_json::from_value(data).unwrap();
            assert_eq!(prefs.opacity(), level);
            let mut frame = FrameData::from_ratatui_buffer(&Buffer::empty(pane), None);
            prefs.paint_pane(&mut frame, pane, &palette);
            assert_eq!(frame.to_ratatui_buffer().unwrap()[(0, 0)].bg, expected);
        }
    }
}
