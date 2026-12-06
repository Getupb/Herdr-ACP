//! Turns a color prompt into a local terminal theme, without running commands.
use super::Palette;
use crate::{i18n::tr, terminal_theme::RgbColor};
use ratatui::style::Color;
use serde::{Deserialize, Serialize};

type Rgb = [u8; 3];
pub(super) const PROMPT_LIMIT: usize = 320;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct PromptTheme {
    pub(super) id: String,
    pub(super) prompt: String,
    #[serde(default)]
    pub(super) published: bool,
    background: Rgb,
    accent: Option<Rgb>,
}

fn mix(a: Rgb, b: Rgb, weight: u16) -> Rgb {
    std::array::from_fn(|i| {
        ((u16::from(a[i]) * (100 - weight) + u16::from(b[i]) * weight) / 100) as u8
    })
}

fn color([r, g, b]: Rgb) -> Color {
    Color::Rgb(r, g, b)
}

fn contrast(a: Rgb, b: Rgb) -> f64 {
    let rgb = |[r, g, b]: Rgb| RgbColor { r, g, b };
    rgb(a).contrast_ratio(rgb(b))
}

fn named_color(text: &str) -> Option<Rgb> {
    let colors: &[(&[&str], Rgb)] = &[
        (
            &[
                "powershell",
                "ps蓝",
                "深蓝",
                "藏蓝",
                "海军蓝",
                "navy",
                "midnight blue",
            ],
            [1, 36, 86],
        ),
        (
            &["深灰", "炭灰", "charcoal", "dark gray", "dark grey"],
            [40, 40, 40],
        ),
        (&["浅灰", "light gray", "light grey"], [224, 227, 232]),
        (
            &["浅蓝", "淡蓝", "天蓝", "light blue", "sky blue"],
            [181, 216, 247],
        ),
        (
            &["浅绿", "淡绿", "薄荷", "light green", "mint"],
            [196, 235, 216],
        ),
        (
            &["奶白", "米白", "米色", "奶油", "cream", "ivory", "beige"],
            [247, 239, 218],
        ),
        (&["金黄", "金色", "暖黄", "gold"], [231, 177, 64]),
        (&["浅紫", "淡紫", "lavender"], [214, 198, 238]),
        (&["青色", "青绿", "teal"], [21, 120, 123]),
        (&["灰", "gray", "grey", "slate"], [63, 66, 72]),
        (&["黑", "black"], [17, 19, 23]),
        (&["白", "white"], [249, 250, 252]),
        (&["蓝", "blue"], [42, 96, 159]),
        (&["绿", "green"], [45, 120, 86]),
        (&["紫", "purple"], [101, 72, 154]),
        (&["粉", "pink", "rose"], [229, 164, 195]),
        (&["橙", "orange"], [216, 123, 67]),
        (&["黄", "yellow"], [233, 206, 112]),
        (&["红", "red", "burgundy"], [153, 58, 75]),
        (&["棕", "咖啡", "brown"], [114, 78, 63]),
    ];
    colors
        .iter()
        .find_map(|(terms, rgb)| terms.iter().any(|term| text.contains(term)).then_some(*rgb))
}

fn parse_color(text: &str) -> Option<Rgb> {
    if let Some(hex) = text.split('#').skip(1).find_map(|s| {
        let hex = s.get(..6)?;
        if !hex.as_bytes().iter().all(u8::is_ascii_hexdigit)
            || s.as_bytes().get(6).is_some_and(u8::is_ascii_hexdigit)
        {
            return None;
        }
        u32::from_str_radix(hex, 16)
            .ok()
            .map(|n| [(n >> 16) as u8, (n >> 8) as u8, n as u8])
    }) {
        return Some(hex);
    }
    let light = ["浅", "淡", "light", "pale", "pastel"]
        .iter()
        .any(|t| text.contains(t));
    let dark = ["深", "暗", "dark"].iter().any(|t| text.contains(t));
    let base = named_color(text).or_else(|| match (light, dark) {
        (true, false) => Some([236, 241, 250]),
        (false, true) => Some([36, 41, 51]),
        _ => None,
    })?;
    Some(if light && !dark && contrast(base, [255; 3]) > 1.7 {
        mix(base, [255; 3], 64)
    } else if dark && !light && contrast(base, [0; 3]) > 4.1 {
        mix(base, [16, 19, 25], 67)
    } else {
        base
    })
}

impl PromptTheme {
    pub(super) fn create(id: String, prompt: &str) -> Result<Self, &'static str> {
        let prompt = prompt.trim();
        if prompt.chars().count() > PROMPT_LIMIT {
            return Err(tr(
                "Keep the description within 320 characters.",
                "提示词请控制在 320 字以内。",
            ));
        }
        let text = prompt.to_lowercase();
        let (body, accent) = text
            .split_once(['，', ',', '；', ';', '。'])
            .or_else(|| text.split_once(" with "))
            .or_else(|| text.split_once("配上"))
            .unwrap_or((&text, ""));
        let background = parse_color(body)
            .or_else(|| parse_color(&text))
            .ok_or_else(|| {
                tr(
                    "Try a color, e.g. navy with gold or #012456.",
                    "请描述颜色，例如「深蓝底，金色点缀」，也可输入 #012456。",
                )
            })?;
        Ok(Self {
            id,
            prompt: prompt.to_owned(),
            published: false,
            background,
            accent: parse_color(accent),
        })
    }

    pub(super) fn palette(&self) -> Palette {
        let bg = self.background;
        let ink = if contrast(bg, [255; 3]) >= contrast(bg, [0; 3]) {
            [255; 3]
        } else {
            [0; 3]
        };
        let legible = |c| {
            color(
                (0..=100)
                    .step_by(5)
                    .map(|w| mix(c, ink, w))
                    .find(|candidate| contrast(*candidate, bg) >= 4.5)
                    .unwrap_or(ink),
            )
        };
        let quieter = |w| color(mix(bg, ink, w));
        let mut p = if ink == [0; 3] {
            Palette::terminal_light()
        } else {
            Palette::terminal_dark()
        };
        p.panel_bg = color(bg);
        p.sidebar_bg = color(bg);
        p.text = color(ink);
        p.overlay0 = legible(mix(bg, ink, 68));
        p.overlay1 = legible(mix(bg, ink, 78));
        p.subtext0 = p.overlay1;
        p.active_row_bg = quieter(10);
        p.selection_bg = quieter(17);
        p.surface0 = quieter(12);
        p.surface1 = quieter(20);
        p.surface_dim = quieter(22);
        p.accent = legible(self.accent.unwrap_or(if ink == [255; 3] {
            [164, 204, 255]
        } else {
            [30, 89, 170]
        }));
        p.accent_fg = Some(p.panel_bg);
        p.blue = p.accent;
        p.green = legible([59, 170, 112]);
        p.yellow = legible([206, 155, 49]);
        p.red = legible([216, 84, 101]);
        p.mauve = legible([167, 105, 219]);
        p.teal = legible([51, 167, 169]);
        p.peach = legible([218, 132, 80]);
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_chinese_english_and_hex_and_starts_as_draft() {
        let dark = PromptTheme::create("prompt-1".into(), "深蓝底，金色点缀").unwrap();
        assert_eq!(dark.background, [1, 36, 86]);
        assert_eq!(dark.accent, Some([231, 177, 64]));
        assert!(!dark.published);
        assert!(!dark.palette().has_light_background());
        let light = PromptTheme::create("prompt-2".into(), "cream with #D77B77").unwrap();
        assert!(light.palette().has_light_background());
        assert!(PromptTheme::create("bad".into(), "hello").is_err());
    }
}
