//! Read-only native rail for the focused ACP console. The producer never needs
//! to start an agent for a view update, and the client never executes outputs.
use super::*;
use crate::i18n::tr;
use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use serde::Deserialize;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

pub(super) fn rail_width(
    available: u16,
    rows: u16,
    collapsed: bool,
    left_width: Option<u16>,
) -> u16 {
    if rows < 4 || available < 50 {
        return 0;
    }
    if collapsed {
        return 4;
    }
    let desired = left_width.unwrap_or_else(|| (available / 4).clamp(16, 32));
    desired.min(available - 34)
}

#[derive(Clone, PartialEq, Deserialize)]
struct Turn {
    number: u64,
    paths: Vec<String>,
    #[serde(default)]
    cloud: Vec<CloudOutput>,
}
#[derive(Clone, PartialEq, Deserialize)]
struct CloudOutput {
    name: String,
    url: String,
}
#[derive(Clone, Copy)]
enum OutputKind {
    Local,
    Cloud,
}
pub(super) struct OutputHit {
    area: Rect,
    turn: usize,
    entry: usize,
    kind: OutputKind,
}
#[derive(Clone, PartialEq, Deserialize)]
struct Index {
    token: String,
    root: PathBuf,
    turns: Vec<Turn>,
}
#[derive(Deserialize)]
struct Descriptor {
    token: String,
}

fn read_small(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let m = path.symlink_metadata().ok()?;
    if !m.is_file() || m.len() > limit {
        return None;
    }
    let mut data = Vec::with_capacity(m.len() as usize);
    fs::File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut data)
        .ok()?;
    (data.len() as u64 <= limit).then_some(data)
}

fn clean(s: &str) -> bool {
    !s.is_empty()
        && s.len() < 4096
        && !s.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

fn valid_relative(s: &str) -> bool {
    clean(s)
        && !s.contains(':')
        && !s.starts_with(['/', '\\'])
        && s.split(['/', '\\'])
            .all(|part| !matches!(part, "" | "." | ".."))
        && Path::new(s)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

fn valid_cloud(item: &CloudOutput) -> bool {
    let Some(url) = item.url.strip_prefix("https://") else {
        return false;
    };
    if !clean(&item.name)
        || item.name.len() > 720
        || item.url.len() > 2048
        || !url
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'\\' | b'"' | b'<' | b'>' | 96))
    {
        return false;
    }
    let host = url.split(['/', '?', '#']).next().unwrap_or("");
    host.contains('.')
        && !host.ends_with(".localhost")
        && host.bytes().any(|b| b.is_ascii_alphabetic())
        && host.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

fn local_absolute(p: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::Prefix;
        p.is_absolute()
            && matches!(p.components().next(), Some(Component::Prefix(c))
          if matches!(c.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
    }
    #[cfg(not(windows))]
    {
        p.is_absolute()
    }
}

fn same_root(root: &Path, known: &[PathBuf]) -> Option<PathBuf> {
    if !local_absolute(root) {
        return None;
    }
    let canon = root.canonicalize().ok()?;
    if !local_absolute(&canon) || !canon.is_dir() {
        return None;
    }
    known
        .iter()
        .any(|p| local_absolute(p) && p.canonicalize().is_ok_and(|v| v == canon))
        .then_some(canon)
}

fn safe_output(root: &Path, rel: &str) -> Option<PathBuf> {
    if !valid_relative(rel) {
        return None;
    }
    let path = root.join(rel).canonicalize().ok()?;
    (local_absolute(&path) && path.starts_with(root) && path.is_file()).then_some(path)
}

fn load_index(desc: &Path, known: &[PathBuf]) -> Option<Index> {
    let cred: Descriptor = serde_json::from_slice(&read_small(desc, 512)?).ok()?;
    if cred.token.len() != 64 || !cred.token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut data: Index = serde_json::from_slice(&read_small(
        &desc.with_extension("outputs.json"),
        256 * 1024,
    )?)
    .ok()?;
    if data.token != cred.token
        || data.turns.len() > 60
        || data
            .turns
            .iter()
            .any(|t| t.paths.len() > 64 || t.cloud.len() > 32)
    {
        return None;
    }
    data.root = same_root(&data.root, known)?;
    for turn in &mut data.turns {
        turn.paths.retain(|p| valid_relative(p));
        turn.cloud.retain(valid_cloud);
    }
    data.turns
        .retain(|t| t.number > 0 && (!t.paths.is_empty() || !t.cloud.is_empty()));
    data.turns.sort_by_key(|t| std::cmp::Reverse(t.number));
    Some(data)
}

#[derive(Default)]
pub(super) struct OutputPanel {
    pub(super) collapsed: bool,
    pane: Option<String>,
    data: Option<Index>,
    last: Option<Instant>,
    scroll: usize,
    max_scroll: usize,
    error: bool,
}

fn clipped_path(s: &str, width: usize) -> String {
    use unicode_width::UnicodeWidthChar;
    if s.width() <= width {
        return s.into();
    }
    let mut used = 1;
    let mut suffix = Vec::new();
    for ch in s.chars().rev() {
        let w = ch.width().unwrap_or(0);
        if used + w > width {
            break;
        }
        used += w;
        suffix.push(ch);
    }
    std::iter::once('\u{2026}')
        .chain(suffix.into_iter().rev())
        .collect()
}

fn format_color(name: &str, palette: &Palette) -> Option<ratatui::style::Color> {
    let leaf = name.rsplit(['/', '\\']).next()?;
    let ext = leaf.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match ext.as_str() {
        "pdf" => palette.red,
        "doc" | "docx" | "odt" | "rtf" => palette.blue,
        "csv" | "tsv" | "xls" | "xlsx" | "xlsm" | "ods" | "parquet" => palette.green,
        "ppt" | "pptx" | "odp" => palette.peach,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "tif" | "tiff" | "ico"
        | "heic" => palette.mauve,
        "zip" | "7z" | "rar" | "gz" | "tgz" | "tar" | "bz2" | "xz" => palette.yellow,
        "js" | "mjs" | "ts" | "py" | "rs" | "html" | "css" | "json" | "toml" | "yaml" | "yml"
        | "ipynb" | "sql" => palette.teal,
        _ => return None,
    })
}

fn visible_file_color(color: ratatui::style::Color, palette: &Palette) -> ratatui::style::Color {
    use crate::terminal_theme::RgbColor;
    use ratatui::style::Color;
    let (Color::Rgb(r, g, b), Color::Rgb(br, bg, bb), Color::Rgb(tr, tg, tb)) =
        (color, palette.sidebar_bg, palette.text)
    else {
        return color;
    };
    let background = RgbColor {
        r: br,
        g: bg,
        b: bb,
    };
    let blend = |from: u8, to: u8, weight: u16| {
        ((u16::from(from) * (100 - weight) + u16::from(to) * weight) / 100) as u8
    };
    (0..=100)
        .step_by(10)
        .map(|weight| RgbColor {
            r: blend(r, tr, weight),
            g: blend(g, tg, weight),
            b: blend(b, tb, weight),
        })
        .find(|candidate| candidate.contrast_ratio(background) >= 4.5)
        .map_or(color, |c| Color::Rgb(c.r, c.g, c.b))
}

impl OutputPanel {
    pub(super) fn render(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        pane: Option<&str>,
        palette: &Palette,
        hits: &mut ShellHitMap,
    ) {
        if area.width < 3 || area.height < 3 {
            return;
        }
        hits.output_area = area;
        let style = Style::default().bg(palette.sidebar_bg).fg(palette.text);
        let muted = style.fg(palette.overlay0);
        buf.set_style(area, style);
        for y in area.y..area.bottom() {
            buf[(area.x, y)]
                .set_symbol("\u{2502}")
                .set_style(style.fg(palette.surface_dim));
        }
        let heading = muted.add_modifier(Modifier::BOLD);
        let footer = area.bottom() - 1;
        hits.output_toggle = Rect::new(area.x + 1, footer, 2, 1);
        buf.set_stringn(
            hits.output_toggle.x,
            footer,
            if self.collapsed {
                "\u{00ab}"
            } else {
                "\u{00bb}"
            },
            1,
            muted,
        );
        if self.collapsed {
            return;
        }
        let x = area.x + 2;
        let w = usize::from(area.width - 2);
        buf.set_stringn(
            x,
            area.y,
            tr("Outputs", "\u{8f93}\u{51fa}\u{7269}"),
            w,
            heading,
        );
        let idx = self
            .data
            .as_ref()
            .filter(|_| pane.is_some() && self.pane.as_deref() == pane);
        let mut lines = Vec::new();
        if let Some(index) = idx {
            for (ti, turn) in index.turns.iter().enumerate() {
                lines.push((
                    format!("{} {}", tr("Turn", "\u{7b2c}"), turn.number) + tr("", " \u{8f6e}"),
                    None,
                ));
                for (pi, path) in turn.paths.iter().enumerate() {
                    lines.push((path.clone(), Some((ti, pi, OutputKind::Local))));
                }
                for (ci, item) in turn.cloud.iter().enumerate() {
                    lines.push((item.name.clone(), Some((ti, ci, OutputKind::Cloud))));
                }
            }
        }
        let n = usize::from(area.height - 2);
        self.max_scroll = lines.len().saturating_sub(n);
        self.scroll = self.scroll.min(self.max_scroll);
        if lines.is_empty() {
            buf.set_stringn(x, area.y + 1, tr("No outputs yet", "暂无输出物"), w, muted);
        }
        for (offset, (label, entry)) in lines.iter().skip(self.scroll).take(n).enumerate() {
            let y = area.y + 1 + offset as u16;
            let download = tr("[Download]", "[\u{4e0b}\u{8f7d}]");
            let badge = download.width();
            let name_width = if matches!(entry, Some((_, _, OutputKind::Cloud))) {
                w.saturating_sub(badge + 1)
            } else {
                w
            };
            let label_style = if let Some((turn, entry, kind)) = *entry {
                let color = format_color(label, palette).or_else(|| match kind {
                    OutputKind::Local => None,
                    OutputKind::Cloud => {
                        let item = idx?.turns.get(turn)?.cloud.get(entry)?;
                        let remote_path = item.url.strip_prefix("https://")?.split_once('/')?.1;
                        format_color(remote_path.split(['?', '#']).next()?, palette)
                    }
                });
                style.fg(color.map_or(palette.text, |c| visible_file_color(c, palette)))
            } else {
                heading
            };
            buf.set_stringn(
                x,
                y,
                clipped_path(label, name_width),
                name_width,
                label_style,
            );
            if let Some((turn, entry, kind)) = *entry {
                let hit = match kind {
                    OutputKind::Local => Rect::new(x, y, w as u16, 1),
                    OutputKind::Cloud => {
                        let col = area.right() - badge as u16;
                        buf.set_stringn(col, y, download, badge, style.fg(palette.accent));
                        Rect::new(col, y, badge as u16, 1)
                    }
                };
                hits.output_rows.push(OutputHit {
                    area: hit,
                    turn,
                    entry,
                    kind,
                });
            }
        }
        let tip = if self.error {
            tr(
                "File unavailable",
                "\u{6587}\u{4ef6}\u{65e0}\u{6cd5}\u{5b9a}\u{4f4d}",
            )
        } else if !lines.is_empty() {
            tr(
                "Click to locate",
                "\u{70b9}\u{51fb}\u{5b9a}\u{4f4d}\u{6587}\u{4ef6}",
            )
        } else {
            ""
        };
        buf.set_stringn(x + 2, footer, tip, w.saturating_sub(2), muted);
    }
}

fn current_address(state: &ClientShellState) -> Option<(String, PathBuf, Vec<PathBuf>)> {
    if !state.routes_tabs_to_acp() {
        return None;
    }
    let snapshot = state.snapshot.as_deref()?;
    let pane = snapshot.focused_pane_id.as_deref()?;
    let entry = snapshot.panes.iter().find(|p| p.pane_id == pane)?;
    let helper = super::acp_tab_controls::helper_path()?;
    let desc = super::acp_tab_controls::descriptor_path(
        &helper,
        &crate::api::socket_path().to_string_lossy(),
        pane,
    )?;
    let mut known: Vec<PathBuf> = entry.cwd.iter().map(PathBuf::from).collect();
    if let Some(ws) = snapshot
        .workspaces
        .iter()
        .find(|w| w.workspace_id == entry.workspace_id)
    {
        known.push(PathBuf::from(&ws.new_workspace_cwd));
    }
    Some((pane.to_owned(), desc, known))
}

impl ClientShellState {
    pub(crate) fn tick_outputs(&mut self, now: Instant) -> bool {
        if !self.routes_tabs_to_acp() || self.outputs.collapsed {
            return false;
        }
        if self
            .last_composed_size
            .is_none_or(|(w, h)| self.layout(w, h).pane_surface.right() == w)
        {
            return false;
        }
        let pane = self
            .snapshot
            .as_ref()
            .and_then(|s| s.focused_pane_id.as_deref());
        if pane == self.outputs.pane.as_deref()
            && self
                .outputs
                .last
                .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(1))
        {
            return false;
        }
        let data = current_address(self).and_then(|(_, file, dirs)| load_index(&file, &dirs));
        self.outputs.last = Some(now);
        if pane == self.outputs.pane.as_deref() && self.outputs.data == data {
            return false;
        }
        self.outputs.pane = pane.map(str::to_owned);
        self.outputs.data = data;
        self.outputs.scroll = 0;
        self.outputs.error = false;
        true
    }

    pub(super) fn route_outputs_mouse(
        &mut self,
        mouse: MouseEvent,
        out: &mut ClientShellInput,
    ) -> bool {
        if !self.config.mouse_capture
            || self.overlay.is_some()
            || self.chrome_drag.is_some()
            || !super::contains(self.hits.output_area, (mouse.column, mouse.row))
        {
            return false;
        }
        match mouse.kind {
            MouseEventKind::ScrollUp => self.outputs.scroll = self.outputs.scroll.saturating_sub(3),
            MouseEventKind::ScrollDown => {
                self.outputs.scroll = self
                    .outputs
                    .scroll
                    .saturating_add(3)
                    .min(self.outputs.max_scroll)
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if super::contains(self.hits.output_toggle, (mouse.column, mouse.row)) {
                    self.outputs.collapsed = !self.outputs.collapsed;
                    self.outputs.last = None;
                    self.invalidate_pane_surface();
                    out.resize = true;
                } else if let Some(hit) = self
                    .hits
                    .output_rows
                    .iter()
                    .find(|hit| super::contains(hit.area, (mouse.column, mouse.row)))
                {
                    // Re-check token, focused pane, root and exact turn/entry at use time.
                    self.outputs.error = (|| {
                        let (pane, desc, known) = current_address(self)?;
                        if Some(pane.as_str()) != self.outputs.pane.as_deref() {
                            return None;
                        }
                        let shown = self.outputs.data.as_ref()?;
                        let latest = load_index(&desc, &known)?;
                        if latest.token != shown.token || latest.root != shown.root {
                            return None;
                        }
                        let turn = shown.turns.get(hit.turn)?;
                        let latest_turn = latest.turns.iter().find(|t| t.number == turn.number)?;
                        match hit.kind {
                            OutputKind::Local => {
                                let rel = turn.paths.get(hit.entry)?;
                                if !latest_turn.paths.contains(rel) {
                                    return None;
                                }
                                reveal(&safe_output(&latest.root, rel)?).ok()
                            }
                            OutputKind::Cloud => {
                                let item = turn.cloud.get(hit.entry)?;
                                if !latest_turn.cloud.contains(item) || !valid_cloud(item) {
                                    return None;
                                }
                                out.actions
                                    .push(ClientShellAction::OpenSafeWebUrl(item.url.clone()));
                                Some(())
                            }
                        }
                    })()
                    .is_none();
                }
            }
            _ => return true,
        }
        out.repaint = true;
        true
    }
}

// Always reveal, never execute a file (including scripts, shortcuts and binaries).
#[cfg(windows)]
fn reveal(path: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    let value = path.to_str().ok_or(std::io::ErrorKind::InvalidInput)?;
    let value = value.strip_prefix(r"\\?\").unwrap_or(value);
    if !clean(value) || value.contains('"') {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let exe = PathBuf::from(std::env::var_os("SystemRoot").ok_or(std::io::ErrorKind::NotFound)?)
        .join("explorer.exe");
    std::process::Command::new(exe)
        .raw_arg(format!("/select,\"{value}\""))
        .spawn()?;
    Ok(())
}
#[cfg(target_os = "macos")]
fn reveal(path: &Path) -> std::io::Result<()> {
    std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn()?;
    Ok(())
}
#[cfg(all(not(windows), not(target_os = "macos")))]
fn reveal(path: &Path) -> std::io::Result<()> {
    std::process::Command::new("xdg-open")
        .arg(path.parent().ok_or(std::io::ErrorKind::InvalidInput)?)
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout_reserves_space_without_squeezing_chat() {
        assert_eq!(rail_width(40, 20, false, None), 0);
        assert_eq!(rail_width(90, 3, false, None), 0);
        assert_eq!(rail_width(50, 20, false, None), 16);
        assert_eq!(rail_width(90, 24, true, None), 4);
        assert_eq!(rail_width(160, 24, false, None), 32);
        assert_eq!(rail_width(100, 24, false, Some(26)), 26);
        assert_eq!(rail_width(55, 24, false, Some(26)), 21);
        assert_eq!(rail_width(100, 24, true, Some(26)), 4);
    }

    #[test]
    fn rendered_cloud_row_has_a_separate_download_target_and_toggle() {
        use crossterm::event::KeyModifiers;
        let config = ClientShellConfig::from_config(&crate::config::Config::default());
        let mut state = ClientShellState::new(config);
        state.config.mouse_capture = true;
        state.outputs.pane = Some("fixture".into());
        state.outputs.data = Some(Index {
            token: "a".repeat(64),
            root: PathBuf::new(),
            turns: vec![Turn {
                number: 1,
                paths: vec!["local.md".into()],
                cloud: vec![CloudOutput {
                    name: "remote.pdf".into(),
                    url: "https://files.example.com/out.pdf".into(),
                }],
            }],
        });
        let area = Rect::new(0, 0, 26, 8);
        let mut buffer = Buffer::empty(area);
        let palette = state.config.palette.clone();
        let redraw = |state: &mut ClientShellState, buf: &mut Buffer, area| {
            state
                .outputs
                .render(buf, area, Some("fixture"), &palette, &mut state.hits);
        };
        redraw(&mut state, &mut buffer, area);
        assert_eq!(buffer[(2, 0)].fg, palette.overlay0);
        assert!(buffer[(2, 0)].modifier.contains(Modifier::BOLD));
        let [local, cloud] = state.hits.output_rows.as_slice() else {
            panic!("expected both outputs");
        };
        assert!(matches!(local.kind, OutputKind::Local));
        assert!(matches!(cloud.kind, OutputKind::Cloud));
        assert!(cloud.area.x > local.area.x);
        assert_eq!(cloud.area.right(), area.right());
        assert!(!super::super::contains(cloud.area, (2, cloud.area.y)));
        assert_eq!(buffer[(cloud.area.x, cloud.area.y)].symbol(), "[");
        assert_eq!(buffer[(2, cloud.area.y)].fg, palette.red);
        assert_eq!(buffer[(2, local.area.y)].fg, palette.text);
        assert_eq!(state.hits.output_toggle.y, area.bottom() - 1);
        assert_eq!(buffer[(1, area.bottom() - 1)].symbol(), "\u{00bb}");
        let toggle = |state: &mut ClientShellState| {
            let mut out = ClientShellInput::default();
            let hit = state.hits.output_toggle;
            let event = MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: hit.x,
                row: hit.y,
                modifiers: KeyModifiers::empty(),
            };
            assert!(state.route_outputs_mouse(event, &mut out));
            assert!(out.repaint && out.resize && out.actions.is_empty());
        };
        toggle(&mut state);
        assert!(state.outputs.collapsed);
        let closed = Rect::new(22, 0, 4, 8);
        let mut compact = Buffer::empty(area);
        redraw(&mut state, &mut compact, closed);
        assert!(state.hits.output_rows.is_empty());
        assert_eq!(compact[(23, closed.bottom() - 1)].symbol(), "\u{00ab}");
        toggle(&mut state);
        assert!(!state.outputs.collapsed);
        redraw(&mut state, &mut buffer, area);
        assert_eq!(state.hits.output_rows.len(), 2);
    }

    #[test]
    fn common_artifact_formats_get_distinct_colors_independently_of_case() {
        let p = Palette::terminal_dark();
        assert_eq!(format_color("reports/out.PDF", &p), Some(p.red));
        assert_eq!(format_color("reports\\out.DocX", &p), Some(p.blue));
        assert_eq!(format_color("out.xlsx", &p), Some(p.green));
        assert_eq!(format_color("out.PPTX", &p), Some(p.peach));
        assert_eq!(format_color("out.svg", &p), Some(p.mauve));
        assert_eq!(format_color("out.tar.gz", &p), Some(p.yellow));
        assert_eq!(format_color("out.py", &p), Some(p.teal));
        assert_eq!(format_color("file.unknown", &p), None);
    }

    #[test]
    fn outputs_require_a_live_token_known_workspace_and_real_file() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp =
            std::env::temp_dir().join(format!("herdr-output-test-{}-{nonce}", std::process::id()));
        fs::create_dir(&tmp).unwrap();
        let root = tmp.canonicalize().unwrap();
        let desc = root.join("pane.json");
        let token = "a".repeat(64);
        let dir = root.join("project");
        fs::create_dir(&dir).unwrap();
        let out = dir.join("result.txt");
        fs::write(&out, "test").unwrap();
        fs::write(
            &desc,
            serde_json::to_vec(&serde_json::json!({"token": token})).unwrap(),
        )
        .unwrap();
        fs::write(desc.with_extension("outputs.json"),serde_json::to_vec(&serde_json::json!({"token":token,"root":dir,"turns":[{"number":1,"paths":["result.txt","../pane.json"],"cloud":[{"name":"Slides","url":"https://files.example.org/slides.pdf?dl=1"},{"name":"unsafe","url":"https://files.example.org@evil.example.com/a.pdf"}]}]})).unwrap()).unwrap();
        assert!(load_index(&desc, std::slice::from_ref(&root)).is_none());
        let valid = load_index(&desc, std::slice::from_ref(&dir)).unwrap();
        assert_eq!(valid.turns[0].paths, &["result.txt"]);
        assert_eq!(valid.turns[0].cloud.len(), 1);
        assert!(safe_output(&valid.root, "result.txt").is_some());
        for p in [
            "../pane.json",
            "C:\\bad",
            "//host/share",
            "result.txt:bad",
            ".",
        ] {
            assert!(safe_output(&valid.root, p).is_none());
        }
        fs::remove_file(out).unwrap();
        assert!(safe_output(&valid.root, "result.txt").is_none());
        fs::write(&desc, r#"{"token":"old"}"#).unwrap();
        assert!(load_index(&desc, std::slice::from_ref(&dir)).is_none());
        fs::remove_file(desc.with_extension("outputs.json")).unwrap();
        fs::remove_file(desc).unwrap();
        fs::remove_dir(dir).unwrap();
        fs::remove_dir(tmp).unwrap();
    }
}
