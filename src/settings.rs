use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ThemeKind {
    System,
    Dark,
    Light,
    Oled,
    Midnight,
    Forest,
    Sand,
    Custom,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToolbarStyle {
    Icons,
    Text,
    Both,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Density {
    Compact,
    Normal,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SizeBase {
    Binary,
    Decimal,
}

#[derive(Clone)]
pub struct Palette {
    pub bg: u32,
    pub chrome: u32,
    pub panel: u32,
    pub text: u32,
    pub muted: u32,
    pub text2: u32,
    pub accent: u32,
    pub focus: u32,
    pub select: u32,
    pub hover: u32,
    pub row_alt: u32,
    pub button: u32,
    pub bar: u32,
    pub bar_track: u32,
    pub danger: u32,
    pub status: u32,
}

#[derive(Clone)]
pub struct Settings {
    pub theme: ThemeKind,
    pub palette: Palette,
    pub density: Density,
    pub toolbar: ToolbarStyle,
    pub show_icons: bool,
    pub compact_window: bool,
    pub use_windows_accent: bool,
    pub font_size: f32,
    pub show_map: bool,
    pub show_types: bool,
    pub alt_rows: bool,
    pub show_percent: bool,
    pub show_counts: bool,
    pub size_base: SizeBase,
    pub workers: u32,
    pub skip_hidden: bool,
    pub skip_system: bool,
    pub confirm_recycle: bool,
    pub path_enter_explorer: bool,
    pub remember_window: bool,
    pub restore_last: bool,
    pub last_path: String,
    pub split: f32,
    pub win_x: i32,
    pub win_y: i32,
    pub win_w: i32,
    pub win_h: i32,
}

impl Settings {
    pub fn load() -> Self {
        let mut settings = Self::default();
        let Ok(text) = fs::read_to_string(config_path()).or_else(|_| fs::read_to_string(legacy_config_path())) else {
            return settings;
        };
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            settings.apply(key.trim(), value.trim());
        }
        settings.resolve();
        settings.font_size = settings.font_size.clamp(11.0, 18.0);
        settings.split = settings.split.clamp(0.28, 0.62);
        settings
    }

    pub fn save(&self) {
        let path = config_path();
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let _ = fs::write(path, self.serialize());
    }

    pub fn apply_theme(&mut self, theme: ThemeKind) {
        self.theme = theme;
        self.resolve();
        self.save();
    }

    pub fn resolve(&mut self) {
        if self.theme != ThemeKind::Custom {
            self.palette = palette_for(self.resolved_theme());
        }
        if self.use_windows_accent {
            if let Some(accent) = windows_accent() {
                self.palette.accent = accent;
                self.palette.focus = accent;
                self.palette.bar = accent;
            }
        }
    }

    pub fn resolved_theme(&self) -> ThemeKind {
        if self.theme == ThemeKind::System {
            if windows_light() {
                ThemeKind::Light
            } else {
                ThemeKind::Dark
            }
        } else {
            self.theme
        }
    }

    pub fn set_color(&mut self, slot: ColorSlot, color: u32) {
        self.theme = ThemeKind::Custom;
        match slot {
            ColorSlot::Bg => self.palette.bg = color,
            ColorSlot::Chrome => self.palette.chrome = color,
            ColorSlot::Panel => self.palette.panel = color,
            ColorSlot::Text => self.palette.text = color,
            ColorSlot::Accent => self.palette.accent = color,
            ColorSlot::Focus => self.palette.focus = color,
            ColorSlot::Hover => self.palette.hover = color,
            ColorSlot::Muted => self.palette.muted = color,
            ColorSlot::Select => self.palette.select = color,
        }
        self.save();
    }

    pub fn reset(&mut self) {
        *self = Self::default();
        self.save();
    }

    pub fn row_h(&self) -> f32 {
        match self.density {
            Density::Compact => 22.0,
            Density::Normal => 28.0,
        }
    }

    pub fn size_unit(&self) -> u64 {
        match self.size_base {
            SizeBase::Binary => 1024,
            SizeBase::Decimal => 1000,
        }
    }

    fn apply(&mut self, key: &str, value: &str) {
        match key {
            "theme" => {
                self.theme = match value {
                    "system" => ThemeKind::System,
                    "light" => ThemeKind::Light,
                    "oled" => ThemeKind::Oled,
                    "midnight" => ThemeKind::Midnight,
                    "forest" => ThemeKind::Forest,
                    "sand" => ThemeKind::Sand,
                    "custom" => ThemeKind::Custom,
                    _ => ThemeKind::Dark,
                }
            }
            "toolbar" => {
                self.toolbar = match value {
                    "icons" => ToolbarStyle::Icons,
                    "text" => ToolbarStyle::Text,
                    _ => ToolbarStyle::Both,
                }
            }
            "show_icons" => self.show_icons = value == "1",
            "compact_window" => self.compact_window = value == "1",
            "use_windows_accent" => self.use_windows_accent = value == "1",
            "density" => {
                self.density = if value == "normal" {
                    Density::Normal
                } else {
                    Density::Compact
                }
            }
            "font_size" => {
                if let Ok(v) = value.parse() {
                    self.font_size = v;
                }
            }
            "show_map" => self.show_map = value == "1",
            "show_types" => self.show_types = value == "1",
            "alt_rows" => self.alt_rows = value == "1",
            "show_percent" => self.show_percent = value == "1",
            "show_counts" => self.show_counts = value == "1",
            "size_base" => {
                self.size_base = if value == "decimal" {
                    SizeBase::Decimal
                } else {
                    SizeBase::Binary
                }
            }
            "workers" => {
                if let Ok(v) = value.parse() {
                    self.workers = v;
                }
            }
            "skip_hidden" => self.skip_hidden = value == "1",
            "skip_system" => self.skip_system = value == "1",
            "confirm_recycle" => self.confirm_recycle = value == "1",
            "path_enter_explorer" => self.path_enter_explorer = value == "1",
            "remember_window" => self.remember_window = value == "1",
            "restore_last" => self.restore_last = value == "1",
            "last_path" => self.last_path = value.to_string(),
            "split" => {
                if let Ok(v) = value.parse() {
                    self.split = v;
                }
            }
            "win_x" => self.win_x = value.parse().unwrap_or(self.win_x),
            "win_y" => self.win_y = value.parse().unwrap_or(self.win_y),
            "win_w" => self.win_w = value.parse().unwrap_or(self.win_w),
            "win_h" => self.win_h = value.parse().unwrap_or(self.win_h),
            "bg" => self.palette.bg = parse_hex(value, self.palette.bg),
            "chrome" => self.palette.chrome = parse_hex(value, self.palette.chrome),
            "panel" => self.palette.panel = parse_hex(value, self.palette.panel),
            "text" => self.palette.text = parse_hex(value, self.palette.text),
            "muted" => self.palette.muted = parse_hex(value, self.palette.muted),
            "text2" => self.palette.text2 = parse_hex(value, self.palette.text2),
            "accent" => self.palette.accent = parse_hex(value, self.palette.accent),
            "focus" => self.palette.focus = parse_hex(value, self.palette.focus),
            "select" => self.palette.select = parse_hex(value, self.palette.select),
            "hover" => self.palette.hover = parse_hex(value, self.palette.hover),
            "row_alt" => self.palette.row_alt = parse_hex(value, self.palette.row_alt),
            "button" => self.palette.button = parse_hex(value, self.palette.button),
            "bar" => self.palette.bar = parse_hex(value, self.palette.bar),
            "bar_track" => self.palette.bar_track = parse_hex(value, self.palette.bar_track),
            "danger" => self.palette.danger = parse_hex(value, self.palette.danger),
            "status" => self.palette.status = parse_hex(value, self.palette.status),
            _ => {}
        }
    }

    fn serialize(&self) -> String {
        let theme = match self.theme {
            ThemeKind::System => "system",
            ThemeKind::Dark => "dark",
            ThemeKind::Light => "light",
            ThemeKind::Oled => "oled",
            ThemeKind::Midnight => "midnight",
            ThemeKind::Forest => "forest",
            ThemeKind::Sand => "sand",
            ThemeKind::Custom => "custom",
        };
        let toolbar = match self.toolbar {
            ToolbarStyle::Icons => "icons",
            ToolbarStyle::Text => "text",
            ToolbarStyle::Both => "both",
        };
        format!(
            "theme={theme}\n\
             density={}\n\
             toolbar={toolbar}\n\
             show_icons={}\n\
             compact_window={}\n\
             use_windows_accent={}\n\
             font_size={}\n\
             show_map={}\n\
             show_types={}\n\
             alt_rows={}\n\
             show_percent={}\n\
             show_counts={}\n\
             size_base={}\n\
             workers={}\n\
             skip_hidden={}\n\
             skip_system={}\n\
             confirm_recycle={}\n\
             path_enter_explorer={}\n\
             remember_window={}\n\
             restore_last={}\n\
             last_path={}\n\
             split={}\n\
             win_x={}\n\
             win_y={}\n\
             win_w={}\n\
             win_h={}\n\
             bg={:06X}\n\
             chrome={:06X}\n\
             panel={:06X}\n\
             text={:06X}\n\
             muted={:06X}\n\
             text2={:06X}\n\
             accent={:06X}\n\
             focus={:06X}\n\
             select={:06X}\n\
             hover={:06X}\n\
             row_alt={:06X}\n\
             button={:06X}\n\
             bar={:06X}\n\
             bar_track={:06X}\n\
             danger={:06X}\n\
             status={:06X}\n",
            if self.density == Density::Normal {
                "normal"
            } else {
                "compact"
            },
            bit(self.show_icons),
            bit(self.compact_window),
            bit(self.use_windows_accent),
            self.font_size,
            bit(self.show_map),
            bit(self.show_types),
            bit(self.alt_rows),
            bit(self.show_percent),
            bit(self.show_counts),
            if self.size_base == SizeBase::Decimal {
                "decimal"
            } else {
                "binary"
            },
            self.workers,
            bit(self.skip_hidden),
            bit(self.skip_system),
            bit(self.confirm_recycle),
            bit(self.path_enter_explorer),
            bit(self.remember_window),
            bit(self.restore_last),
            self.last_path,
            self.split,
            self.win_x,
            self.win_y,
            self.win_w,
            self.win_h,
            self.palette.bg,
            self.palette.chrome,
            self.palette.panel,
            self.palette.text,
            self.palette.muted,
            self.palette.text2,
            self.palette.accent,
            self.palette.focus,
            self.palette.select,
            self.palette.hover,
            self.palette.row_alt,
            self.palette.button,
            self.palette.bar,
            self.palette.bar_track,
            self.palette.danger,
            self.palette.status,
        )
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeKind::Dark,
            palette: palette_for(ThemeKind::Dark),
            density: Density::Compact,
            toolbar: ToolbarStyle::Both,
            show_icons: true,
            compact_window: true,
            use_windows_accent: false,
            font_size: 13.0,
            show_map: true,
            show_types: true,
            alt_rows: true,
            show_percent: true,
            show_counts: true,
            size_base: SizeBase::Binary,
            workers: 0,
            skip_hidden: false,
            skip_system: false,
            confirm_recycle: true,
            path_enter_explorer: true,
            remember_window: true,
            restore_last: false,
            last_path: String::new(),
            split: 0.42,
            win_x: i32::MIN,
            win_y: i32::MIN,
            win_w: 1120,
            win_h: 720,
        }
    }
}

#[derive(Clone, Copy)]
pub enum ColorSlot {
    Bg,
    Chrome,
    Panel,
    Text,
    Accent,
    Focus,
    Hover,
    Muted,
    Select,
}

pub const SWATCHES: [u32; 16] = [
    0x1B1D21, 0x121417, 0x0F1720, 0x14201A, 0xF4F1EA, 0xFFFFFF, 0xE8EAED, 0x1F2933, 0x6CB6FF, 0x7EC49A,
    0xE8B86D, 0xE06C75, 0xC792EA, 0x56B6C2, 0xF78C6C, 0x82AAFF,
];

pub fn palette_for(theme: ThemeKind) -> Palette {
    match theme {
        ThemeKind::Light => Palette {
            bg: 0xF4F6F8,
            chrome: 0xE7EBF0,
            panel: 0xFFFFFF,
            text: 0x1C2128,
            muted: 0x5C6770,
            text2: 0x3D4650,
            accent: 0x1F6FEB,
            focus: 0x1F6FEB,
            select: 0xD7E6FA,
            hover: 0xEEF2F6,
            row_alt: 0xF7F9FB,
            button: 0xE4E9EF,
            bar: 0x1F6FEB,
            bar_track: 0xD5DCE3,
            danger: 0xC2414B,
            status: 0xE7EBF0,
        },
        ThemeKind::Midnight => Palette {
            bg: 0x0B1220,
            chrome: 0x080E18,
            panel: 0x111A2B,
            text: 0xE6EDF7,
            muted: 0x8AA0B8,
            text2: 0xC5D2E3,
            accent: 0x5B9DFF,
            focus: 0x5B9DFF,
            select: 0x1C3358,
            hover: 0x162338,
            row_alt: 0x0E1726,
            button: 0x18263C,
            bar: 0x5B9DFF,
            bar_track: 0x24344C,
            danger: 0xF07178,
            status: 0x080E18,
        },
        ThemeKind::Forest => Palette {
            bg: 0x121A16,
            chrome: 0x0E1411,
            panel: 0x18211C,
            text: 0xE5EFE8,
            muted: 0x93A89A,
            text2: 0xC9D7CE,
            accent: 0x7EC49A,
            focus: 0x7EC49A,
            select: 0x244233,
            hover: 0x1C2821,
            row_alt: 0x151C18,
            button: 0x223028,
            bar: 0x7EC49A,
            bar_track: 0x2C3B33,
            danger: 0xE06C75,
            status: 0x0E1411,
        },
        ThemeKind::Sand => Palette {
            bg: 0xF3EBDD,
            chrome: 0xE7DCC8,
            panel: 0xFBF6EE,
            text: 0x2C261C,
            muted: 0x6F6454,
            text2: 0x4A4338,
            accent: 0xC4843A,
            focus: 0xC4843A,
            select: 0xE7D3B0,
            hover: 0xEFE4D2,
            row_alt: 0xF7F0E4,
            button: 0xE8DCC8,
            bar: 0xC4843A,
            bar_track: 0xDDD0BA,
            danger: 0xB42318,
            status: 0xE7DCC8,
        },
        ThemeKind::Oled => Palette {
            bg: 0x000000,
            chrome: 0x000000,
            panel: 0x0A0A0A,
            text: 0xF2F2F2,
            muted: 0x9A9A9A,
            text2: 0xD0D0D0,
            accent: 0x6CB6FF,
            focus: 0x6CB6FF,
            select: 0x1A1A1A,
            hover: 0x141414,
            row_alt: 0x080808,
            button: 0x161616,
            bar: 0x6CB6FF,
            bar_track: 0x2A2A2A,
            danger: 0xE06C75,
            status: 0x000000,
        },
        ThemeKind::Dark | ThemeKind::Custom | ThemeKind::System => Palette {
            bg: 0x1B1D21,
            chrome: 0x16181C,
            panel: 0x22252B,
            text: 0xE8EAED,
            muted: 0x9AA0A6,
            text2: 0xC5C9D1,
            accent: 0x6CB6FF,
            focus: 0x6CB6FF,
            select: 0x314056,
            hover: 0x262A31,
            row_alt: 0x1E2126,
            button: 0x2A2F38,
            bar: 0x3D6F9E,
            bar_track: 0x3A404A,
            danger: 0xE06C75,
            status: 0x121417,
        },
    }
}

fn windows_light() -> bool {
    read_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
        "AppsUseLightTheme",
    )
    .unwrap_or(0)
        != 0
}

fn windows_accent() -> Option<u32> {
    let raw = read_dword("Software\\Microsoft\\Windows\\DWM", "AccentColor")
        .or_else(|| read_dword("Software\\Microsoft\\Windows\\DWM", "ColorizationColor"))?;
    // AccentColor is stored as AABBGGRR.
    let r = raw & 0xFF;
    let g = (raw >> 8) & 0xFF;
    let b = (raw >> 16) & 0xFF;
    Some((r << 16) | (g << 8) | b)
}

fn read_dword(subkey: &str, value: &str) -> Option<u32> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let sub: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let name: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let mut data = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    if status.0 == 0 {
        Some(data)
    } else {
        None
    }
}

fn appdata_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn config_path() -> PathBuf {
    appdata_dir().join("Diskora").join("ajustes.ini")
}

fn legacy_config_path() -> PathBuf {
    appdata_dir().join("Analizador").join("ajustes.ini")
}

fn parse_hex(value: &str, fallback: u32) -> u32 {
    u32::from_str_radix(value.trim_start_matches('#'), 16).unwrap_or(fallback)
}

fn bit(v: bool) -> u8 {
    if v {
        1
    } else {
        0
    }
}
