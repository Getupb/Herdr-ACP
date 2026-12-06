//! Import a small, local-only image for the terminal's cell background.
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};

const MAX_WIDTH: u16 = 96;
const MAX_HEIGHT: u16 = 64;
const MAX_RGB: usize = MAX_WIDTH as usize * MAX_HEIGHT as usize * 3;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::client) struct Wallpaper {
    pub(in crate::client) basename: String,
    pub(in crate::client) width: u16,
    pub(in crate::client) height: u16,
    #[serde(with = "pixels")]
    rgb: Vec<u8>,
}

mod pixels {
    use super::*;
    use serde::{Deserializer, Serializer};

    pub fn serialize<S>(value: &[u8], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&STANDARD.encode(value))
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Vec<u8>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let encoded = String::deserialize(deserializer)?;
        if encoded.len() > MAX_RGB.div_ceil(3) * 4 {
            return Err(serde::de::Error::custom("oversized wallpaper pixels"));
        }
        STANDARD.decode(encoded).map_err(serde::de::Error::custom)
    }
}

impl Wallpaper {
    pub(in crate::client) fn is_valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.width <= MAX_WIDTH
            && self.height <= MAX_HEIGHT
            && self.rgb.len() == usize::from(self.width) * usize::from(self.height) * 3
    }

    /// Sample an aspect-fill crop. Terminal glyph cells are approximately
    /// twice as tall as they are wide; use that ratio on legacy terminals.
    pub(in crate::client) fn sample(&self, x: u16, y: u16, w: u16, h: u16) -> (u8, u8, u8) {
        if !self.is_valid() || w == 0 || h == 0 {
            return (0, 0, 0);
        }
        let (width, height) = (f64::from(self.width), f64::from(self.height));
        let target_aspect = f64::from(w) / (2.0 * f64::from(h));
        let crop_w = width.min(height * target_aspect);
        let crop_h = height.min(width / target_aspect);
        let crop_x = f64::from(x.min(w - 1)) + 0.5;
        let crop_y = f64::from(y.min(h - 1)) + 0.5;
        let col = ((width - crop_w) * 0.5 + crop_x / f64::from(w) * crop_w) as usize;
        let row = ((height - crop_h) * 0.5 + crop_y / f64::from(h) * crop_h) as usize;
        let index = 3 * (row * usize::from(self.width) + col);
        (self.rgb[index], self.rgb[index + 1], self.rgb[index + 2])
    }
}

/// Open the local image picker. Run this on a worker thread; it blocks until
/// the dialog is accepted or canceled. Import never sends or stores the source path.
#[cfg(windows)]
pub(in crate::client) fn pick_image() -> Result<Option<Wallpaper>, String> {
    windows::pick_image()
}

#[cfg(not(windows))]
pub(in crate::client) fn pick_image() -> Result<Option<Wallpaper>, String> {
    Err(crate::i18n::tr(
        "The background image picker is available on Windows.",
        "背景图片选择目前仅支持 Windows。",
    )
    .into())
}

#[cfg(windows)]
mod windows {
    use super::*;
    use crate::i18n::tr;
    use std::{
        ffi::OsString,
        fs::File,
        io::{Read, Seek, SeekFrom},
        os::windows::{ffi::OsStringExt, process::CommandExt},
        path::{Component, Path, PathBuf, Prefix},
        process::{Command, Stdio},
    };
    use windows_sys::Win32::{
        Storage::FileSystem::GetDriveTypeW, System::SystemInformation::GetSystemDirectoryW,
    };

    const MAX_FILE: u64 = 16 * 1024 * 1024;

    // Both scripts are static. Neither user-selected filenames nor data are
    // parsed as commands. The decode helper only receives the selected file
    // as its already-open stdin handle.
    const PICKER: &str = r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
$dialog = New-Object System.Windows.Forms.OpenFileDialog
$owner = New-Object System.Windows.Forms.Form
try {
  $dialog.Title = $env:HERDR_WALLPAPER_DIALOG_TITLE
  $dialog.Filter = 'PNG / JPG / BMP (*.png;*.jpg;*.jpeg;*.bmp)|*.png;*.jpg;*.jpeg;*.bmp'
  $dialog.Multiselect = $false
  $dialog.RestoreDirectory = $true
  $dialog.CheckFileExists = $true
  $dialog.CheckPathExists = $true
  $owner.ShowInTaskbar = $false
  $owner.TopMost = $true
  $owner.StartPosition = [System.Windows.Forms.FormStartPosition]::CenterScreen
  $owner.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::None
  $owner.Opacity = 0
  $owner.Show()
  if ($dialog.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) {
    [Console]::Write([Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($dialog.FileName)))
  }
} finally {
  $dialog.Dispose()
  $owner.Dispose()
}
"#;

    const DOWNSAMPLE: &str = r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$source = [Console]::OpenStandardInput()
$stream = New-Object IO.MemoryStream
$image = $bitmap = $graphics = $null
try {
  $scratch = New-Object byte[] 32768
  while (($read = $source.Read($scratch, 0, $scratch.Length)) -gt 0) {
    if (($stream.Length + $read) -gt 16777216) { throw 'size' }
    $stream.Write($scratch, 0, $read)
  }
  $stream.Position = 0
  $image = [System.Drawing.Image]::FromStream($stream, $false, $false)
  $formats = @(
    [System.Drawing.Imaging.ImageFormat]::Png.Guid
    [System.Drawing.Imaging.ImageFormat]::Jpeg.Guid
    [System.Drawing.Imaging.ImageFormat]::Bmp.Guid
  )
  if ($image.RawFormat.Guid -notin $formats) { throw 'format' }
  if ($image.Width -le 0 -or $image.Height -le 0 -or
      $image.Width -gt 8192 -or $image.Height -gt 8192 -or
      ([long]$image.Width * [long]$image.Height) -gt 32000000) { throw 'dimensions' }
  $scale = [Math]::Min(1.0, [Math]::Min((96.0 / $image.Width), (64.0 / $image.Height)))
  $w = [Math]::Max(1, [int][Math]::Round($image.Width * $scale))
  $h = [Math]::Max(1, [int][Math]::Round($image.Height * $scale))
  $bitmap = New-Object System.Drawing.Bitmap($w, $h)
  $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
  $graphics.Clear([System.Drawing.Color]::Black)
  $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
  $graphics.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
  $graphics.DrawImage($image, 0, 0, $w, $h)
  $rgb = New-Object byte[] ($w * $h * 3)
  $i = 0
  for ($y = 0; $y -lt $h; $y++) {
    for ($x = 0; $x -lt $w; $x++) {
      $color = $bitmap.GetPixel($x, $y)
      $rgb[$i++] = $color.R
      $rgb[$i++] = $color.G
      $rgb[$i++] = $color.B
    }
  }
  [Console]::Write("$w $h " + [Convert]::ToBase64String($rgb))
} catch {
  if ($_.Exception.Message -eq 'dimensions') {
    [Console]::Write('dimensions')
    exit 2
  }
  exit 1
} finally {
  if ($graphics) { $graphics.Dispose() }
  if ($bitmap) { $bitmap.Dispose() }
  if ($image) { $image.Dispose() }
  $stream.Dispose()
  $source.Dispose()
}
"#;

    fn system_powershell(script: &str) -> Result<Command, String> {
        let mut system_directory = [0u16; 32768];
        let len = unsafe {
            GetSystemDirectoryW(system_directory.as_mut_ptr(), system_directory.len() as u32)
        } as usize;
        if len == 0 || len >= system_directory.len() {
            return Err(tr(
                "Could not locate the Windows image helper.",
                "找不到 Windows 图片组件。",
            )
            .into());
        }
        let mut exe = PathBuf::from(OsString::from_wide(&system_directory[..len]));
        exe.push(r"WindowsPowerShell\v1.0\powershell.exe");
        let bytes: Vec<_> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let mut cmd = Command::new(exe);
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-STA",
            "-EncodedCommand",
        ])
        .arg(STANDARD.encode(bytes))
        .creation_flags(CREATE_NO_WINDOW)
        .stderr(Stdio::null());
        Ok(cmd)
    }

    fn local_disk(path: &Path) -> bool {
        let drive = match path.components().next() {
            Some(Component::Prefix(prefix)) => match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => letter,
                _ => return false,
            },
            _ => return false,
        };
        let root = [u16::from(drive), b':' as u16, b'\\' as u16, 0];
        matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 5 | 6)
    }

    pub(super) fn pick_image() -> Result<Option<Wallpaper>, String> {
        let title = tr("Select a background image", "选择背景图片");
        let error = tr("Could not open the image picker.", "无法打开图片选择窗口。");
        let picked = system_powershell(PICKER)?
            .env("HERDR_WALLPAPER_DIALOG_TITLE", title)
            .stdin(Stdio::null())
            .output()
            .map_err(|_| error.to_owned())?;
        if !picked.status.success() {
            return Err(error.into());
        }
        if picked.stdout.is_empty() {
            return Ok(None);
        }
        if picked.stdout.len() > 128 * 1024 {
            return Err(error.into());
        }
        let path = STANDARD
            .decode(picked.stdout)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .ok_or_else(|| error.to_owned())?;
        decode_file(Path::new(&path)).map(Some)
    }

    fn decode_file(path: &Path) -> Result<Wallpaper, String> {
        let local_error = tr(
            "Choose an image from a local drive.",
            "请选择本地磁盘上的图片。",
        );
        let file_error = tr("Could not read the selected image.", "无法读取所选图片。");
        let format_error = tr(
            "Choose a PNG, JPG, or BMP image.",
            "请选择 PNG、JPG 或 BMP 图片。",
        );
        if !path.is_absolute() || !local_disk(path) {
            return Err(local_error.into());
        }
        let canonical = path.canonicalize().map_err(|_| file_error.to_owned())?;
        if !local_disk(&canonical) {
            return Err(local_error.into());
        }
        let ext = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let mut file = File::open(canonical).map_err(|_| file_error.to_owned())?;
        let metadata = file.metadata().map_err(|_| file_error.to_owned())?;
        if !metadata.is_file() {
            return Err(file_error.into());
        }
        if metadata.len() > MAX_FILE {
            return Err(tr(
                "Choose an image no larger than 16 MB.",
                "请选择不超过 16 MB 的图片。",
            )
            .into());
        }
        let mut magic = [0u8; 8];
        file.read_exact(&mut magic)
            .map_err(|_| format_error.to_owned())?;
        let recognized = match ext.as_str() {
            "png" => &magic == b"\x89PNG\r\n\x1a\n",
            "jpeg" | "jpg" => magic.starts_with(&[0xff, 0xd8, 0xff]),
            "bmp" => magic.starts_with(b"BM"),
            _ => false,
        };
        if !recognized {
            return Err(format_error.into());
        }
        file.seek(SeekFrom::Start(0))
            .map_err(|_| file_error.to_owned())?;
        let output = system_powershell(DOWNSAMPLE)?
            .stdin(Stdio::from(file))
            .output()
            .map_err(|_| file_error.to_owned())?;
        if !output.status.success() {
            return Err(if output.stdout == b"dimensions" {
                tr(
                    "Choose an image under 32 megapixels and 8192 px per side.",
                    "请选择不超过 3200 万像素、单边不超过 8192 像素的图片。",
                )
            } else {
                file_error
            }
            .into());
        }
        let decoded = std::str::from_utf8(&output.stdout)
            .ok()
            .and_then(|text| {
                let mut fields = text.split_ascii_whitespace();
                let basename: String = path
                    .file_name()?
                    .to_string_lossy()
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(120)
                    .collect();
                let width = fields.next()?.parse().ok()?;
                let height = fields.next()?.parse().ok()?;
                let rgb = fields.next()?;
                if rgb.len() > MAX_RGB.div_ceil(3) * 4 {
                    return None;
                }
                let rgb = STANDARD.decode(rgb).ok()?;
                Some(Wallpaper {
                    basename,
                    width,
                    height,
                    rgb,
                })
            })
            .filter(Wallpaper::is_valid)
            .ok_or_else(|| file_error.to_owned())?;
        Ok(decoded)
    }

    #[cfg(test)]
    #[test]
    fn bounded_decoder_imports_a_local_bmp() {
        let test = std::env::temp_dir().join(format!(
            "herdr-wallpaper-{}-{}.bmp",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut bmp = vec![
            66, 77, 58, 0, 0, 0, 0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1,
            0, 24, 0,
        ];
        bmp.resize(54, 0);
        bmp.extend_from_slice(&[20, 60, 220, 0]);
        std::fs::write(&test, bmp).unwrap();
        let result = decode_file(&test);
        let _ = std::fs::remove_file(&test);
        let imported = result.expect("synthetic local BMP");
        assert_eq!((imported.width, imported.height), (1, 1));
        let (r, g, b) = imported.sample(0, 0, 1, 1);
        assert!(r >= 200 && (50..=70).contains(&g) && b <= 30, "{r},{g},{b}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aspect_fill_samples_middle_of_a_wide_image_and_serializes_bounded_rgb() {
        let wallpaper = Wallpaper {
            basename: "wallpaper.png".into(),
            width: 4,
            height: 2,
            rgb: vec![
                5, 0, 0, 60, 0, 0, 120, 0, 0, 240, 0, 0, 5, 0, 0, 60, 0, 0, 120, 0, 0, 240, 0, 0,
            ],
        };
        assert_eq!(wallpaper.sample(0, 0, 1, 2), (120, 0, 0));
        assert_eq!(wallpaper.sample(0, 0, 8, 1), (5, 0, 0));
        assert_eq!(wallpaper.sample(100, 0, 8, 1), (240, 0, 0));
        let text = serde_json::to_string(&wallpaper).unwrap();
        assert_eq!(serde_json::from_str::<Wallpaper>(&text).unwrap(), wallpaper);
        let corrupted = r#"{"basename":"broken.png","width":400,"height":2,"rgb":"YQ=="}"#;
        let corrupted: Wallpaper = serde_json::from_str(corrupted).unwrap();
        assert!(!corrupted.is_valid());
        assert_eq!(corrupted.sample(0, 0, 1, 1), (0, 0, 0));
    }
}
