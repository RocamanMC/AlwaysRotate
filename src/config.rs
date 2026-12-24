use egui::Color32;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewState {
    Normal,
    WindowZen,
    Fullscreen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiStyle {
    Retro,
    Modern,
}

impl Default for UiStyle {
    fn default() -> Self {
        Self::Retro
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScalingMode {
    HighQuality,
    Linear,
    NearestNeighbor,
}

impl Default for ScalingMode {
    fn default() -> Self {
        Self::HighQuality
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OnTargetCloseAction {
    Placeholder,
    SwitchToParent,
    CloseApp,
}

impl Default for OnTargetCloseAction {
    fn default() -> Self {
        Self::Placeholder
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomShortcut {
    pub id: String,
    pub name: String,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    #[serde(rename = "vk")]
    pub vk_code: u32,
    #[serde(rename = "text")]
    pub display_text: String,
}

impl CustomShortcut {
    pub fn matches(&self, ctrl: bool, alt: bool, shift: bool, vk: u32) -> bool {
        self.vk_code != 0
            && self.ctrl == ctrl
            && self.alt == alt
            && self.shift == shift
            && self.vk_code == vk
    }
}

#[derive(Debug, Clone)]
pub struct ThemeDefinition {
    pub id: &'static str,
    pub name: &'static str,
    pub bg_void: Color32,     // Fondo más oscuro (viewport / backdrop)
    pub bg_panel: Color32,    // Cabecera, modal, dropdown, burbuja
    pub bg_surface: Color32,  // Botones normales, inputs, filas
    pub bg_hover: Color32,    // Hover de botones/filas
    pub border: Color32,      // Borde crisp principal
    pub border_hi: Color32,   // Borde hover/focus
    pub text_dim: Color32,    // Texto secundario
    pub text_main: Color32,   // Texto principal brillante
    pub accent: Color32,      // Relleno activo / toggled ON
    pub accent_fg: Color32,   // Texto sobre acento
}

pub const AVAILABLE_THEMES: &[ThemeDefinition] = &[
    // Tema por defecto inspirado en el Asset Kit retro (TIME CFKU)
    ThemeDefinition {
        id: "Retro",
        name: "Retro",
        bg_void: rgb(4, 7, 5),
        bg_panel: rgb(11, 19, 13),
        bg_surface: rgb(29, 51, 34),   // #1D3322
        bg_hover: rgb(44, 74, 51),
        border: rgb(58, 92, 67),       // #3A5C43
        border_hi: rgb(124, 161, 133), // #7CA185
        text_dim: rgb(124, 161, 133),  // #7CA185
        text_main: rgb(184, 216, 182), // #B8D8B6
        accent: rgb(184, 216, 182),    // #B8D8B6
        accent_fg: rgb(7, 15, 9),
    },
    ThemeDefinition {
        id: "Indigo",
        name: "Indigo",
        bg_void: rgb(11, 11, 20),       // #0B0B14 morado obsidiana profundo
        bg_panel: rgb(18, 18, 32),      // #121220 panel / barra / modal
        bg_surface: rgb(30, 30, 52),    // #1E1E34 botones y tarjetas
        bg_hover: rgb(44, 44, 76),      // #2C2C4C hover suave
        border: rgb(62, 62, 106),       // #3E3E6A borde violeta discreto
        border_hi: rgb(129, 140, 248),  // #818CF8 acento morado/índigo
        text_dim: rgb(156, 158, 200),   // #9C9EC8 texto secundario
        text_main: rgb(236, 237, 250),  // #ECEDFA texto principal nítido
        accent: rgb(99, 102, 241),      // #6366F1 índigo vibrante
        accent_fg: rgb(255, 255, 255),
    },
    ThemeDefinition {
        id: "Emerald",
        name: "Esmeralda",
        bg_void: rgb(5, 10, 8),
        bg_panel: rgb(11, 20, 16),
        bg_surface: rgb(18, 42, 32),
        bg_hover: rgb(28, 62, 48),
        border: rgb(32, 92, 68),
        border_hi: rgb(52, 211, 153),
        text_dim: rgb(100, 185, 148),
        text_main: rgb(185, 244, 218),
        accent: rgb(110, 231, 183),
        accent_fg: rgb(6, 22, 16),
    },
    ThemeDefinition {
        id: "Amethyst",
        name: "Amatista",
        bg_void: rgb(9, 6, 13),
        bg_panel: rgb(19, 13, 28),
        bg_surface: rgb(38, 24, 58),
        bg_hover: rgb(56, 36, 84),
        border: rgb(92, 56, 138),
        border_hi: rgb(192, 132, 252),
        text_dim: rgb(174, 138, 216),
        text_main: rgb(234, 216, 255),
        accent: rgb(216, 180, 254),
        accent_fg: rgb(20, 8, 34),
    },
    ThemeDefinition {
        id: "Crimson",
        name: "Carmesi",
        bg_void: rgb(12, 6, 7),
        bg_panel: rgb(24, 11, 13),
        bg_surface: rgb(48, 20, 24),
        bg_hover: rgb(68, 28, 34),
        border: rgb(112, 42, 48),
        border_hi: rgb(248, 113, 113),
        text_dim: rgb(208, 136, 140),
        text_main: rgb(255, 208, 210),
        accent: rgb(252, 165, 165),
        accent_fg: rgb(30, 8, 10),
    },
    ThemeDefinition {
        id: "Amber",
        name: "Ambar",
        bg_void: rgb(11, 8, 4),
        bg_panel: rgb(22, 16, 8),
        bg_surface: rgb(46, 32, 14),
        bg_hover: rgb(66, 46, 20),
        border: rgb(112, 78, 28),
        border_hi: rgb(251, 191, 36),
        text_dim: rgb(208, 168, 96),
        text_main: rgb(253, 232, 178),
        accent: rgb(253, 224, 112),
        accent_fg: rgb(28, 18, 4),
    },
    ThemeDefinition {
        id: "Glacier",
        name: "Glaciar",
        bg_void: rgb(5, 10, 13),
        bg_panel: rgb(10, 20, 26),
        bg_surface: rgb(18, 40, 52),
        bg_hover: rgb(26, 58, 76),
        border: rgb(36, 88, 112),
        border_hi: rgb(56, 189, 248),
        text_dim: rgb(110, 184, 212),
        text_main: rgb(194, 238, 252),
        accent: rgb(125, 211, 252),
        accent_fg: rgb(6, 22, 32),
    },
];

pub fn get_theme(id: &str) -> &'static ThemeDefinition {
    AVAILABLE_THEMES
        .iter()
        .find(|t| t.id.eq_ignore_ascii_case(id))
        .unwrap_or(&AVAILABLE_THEMES[0])
}

pub fn default_shortcuts() -> HashMap<String, CustomShortcut> {
    let items = [
        ("Capture", "Capturar ventana", true, true, false, 0x52, "Ctrl + Alt + R"),
        ("RotateCW", "Girar +90°", true, true, false, 0x27, "Ctrl + Alt + →"),
        ("RotateCCW", "Girar -90°", true, true, false, 0x25, "Ctrl + Alt + ←"),
        ("ZenMode", "Modo Ventana", false, false, false, 0x79, "F10"),
        ("Fullscreen", "Pantalla completa", false, false, false, 0x7A, "F11"),
        ("Ghost", "Ocultar original", true, true, false, 0x47, "Ctrl + Alt + G"),
        ("Pin", "Fijo encima", true, true, false, 0x50, "Ctrl + Alt + P"),
        ("Interact", "Alternar clics", true, true, false, 0x49, "Ctrl + Alt + I"),
    ];

    items
        .into_iter()
        .map(|(id, name, ctrl, alt, shift, vk, text)| {
            (
                id.to_string(),
                CustomShortcut {
                    id: id.to_string(),
                    name: name.to_string(),
                    ctrl,
                    alt,
                    shift,
                    vk_code: vk,
                    display_text: text.to_string(),
                },
            )
        })
        .collect()
}

pub const SHORTCUT_ORDER: &[&str] = &[
    "Capture",
    "RotateCW",
    "RotateCCW",
    "ZenMode",
    "Fullscreen",
    "Ghost",
    "Pin",
    "Interact",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default = "default_true")]
    pub remember_state: bool,
    #[serde(default = "default_true")]
    pub sync_target_size: bool,
    #[serde(default = "default_angle")]
    pub last_angle: i32,
    #[serde(default)]
    pub last_target: String,
    #[serde(default = "default_fps")]
    pub target_fps: u32,
    #[serde(default)]
    pub scaling_mode: ScalingMode,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default)]
    pub ui_style: UiStyle,
    #[serde(default = "default_width")]
    pub window_width: f32,
    #[serde(default = "default_height")]
    pub window_height: f32,
    #[serde(default = "default_shortcuts")]
    pub shortcuts: HashMap<String, CustomShortcut>,
    #[serde(default)]
    pub on_target_close_action: OnTargetCloseAction,
}

fn default_true() -> bool {
    true
}
fn default_angle() -> i32 {
    90
}
fn default_fps() -> u32 {
    60
}
fn default_theme() -> String {
    "Retro".to_string()
}
fn default_width() -> f32 {
    880.0
}
fn default_height() -> f32 {
    640.0
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            remember_state: true,
            sync_target_size: true,
            last_angle: 90,
            last_target: String::new(),
            target_fps: 60,
            scaling_mode: ScalingMode::HighQuality,
            theme: default_theme(),
            ui_style: UiStyle::Retro,
            window_width: 880.0,
            window_height: 640.0,
            shortcuts: default_shortcuts(),
            on_target_close_action: OnTargetCloseAction::Placeholder,
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("config.json")))
            .unwrap_or_else(|| PathBuf::from("config.json"))
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(content) = std::fs::read_to_string(&path) {
            let clean = content.trim_start_matches('\u{feff}');
            if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(clean) {
                let defaults = default_shortcuts();
                for (k, v) in defaults {
                    cfg.shortcuts.entry(k).or_insert(v);
                }
                if !cfg.remember_state {
                    cfg.last_angle = 90;
                    cfg.last_target.clear();
                }
                cfg.window_width = cfg.window_width.max(460.0);
                cfg.window_height = cfg.window_height.max(300.0);
                if ![30, 60, 120].contains(&cfg.target_fps) {
                    cfg.target_fps = 60;
                }
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let path = Self::config_path();
        let mut to_save = self.clone();
        if !to_save.remember_state {
            to_save.last_angle = 90;
            to_save.last_target.clear();
        }
        if let Ok(json) = serde_json::to_string_pretty(&to_save) {
            let _ = std::fs::write(path, json);
        }
    }
}

pub fn format_vk_name(vk: u32) -> String {
    match vk {
        0x25 => "←".to_string(),
        0x26 => "↑".to_string(),
        0x27 => "→".to_string(),
        0x28 => "↓".to_string(),
        0x20 => "Space".to_string(),
        0x0D => "Enter".to_string(),
        0x09 => "Tab".to_string(),
        0x1B => "Esc".to_string(),
        0x08 => "Backspace".to_string(),
        0x2E => "Delete".to_string(),
        0x24 => "Home".to_string(),
        0x23 => "End".to_string(),
        0x21 => "PgUp".to_string(),
        0x22 => "PgDn".to_string(),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        _ => format!("VK_{vk:02X}"),
    }
}

pub fn format_key_string(ctrl: bool, alt: bool, shift: bool, vk: u32) -> String {
    let mut parts = Vec::new();
    if ctrl {
        parts.push("Ctrl".to_string());
    }
    if alt {
        parts.push("Alt".to_string());
    }
    if shift {
        parts.push("Shift".to_string());
    }
    parts.push(format_vk_name(vk));
    parts.join(" + ")
}
