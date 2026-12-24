#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod capture;
mod config;
mod icons;
mod win32;

use capture::{capture_window, CapturedFrame};
use config::{
    default_shortcuts, format_key_string, get_theme, AppConfig, OnTargetCloseAction, ScalingMode,
    ThemeDefinition, UiStyle, ViewState, AVAILABLE_THEMES, SHORTCUT_ORDER,
};
use crossbeam_channel::{bounded, Receiver};
use eframe::egui;
use egui::{
    Align2, Color32, ColorImage, CursorIcon, FontData, FontDefinitions, FontFamily, Key, Margin,
    Pos2, Rect, RichText, Rounding, Sense, Stroke, TextureHandle, TextureOptions, Vec2,
    ViewportBuilder, ViewportCommand,
};
use icons::Icon;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use win32::{
    enforce_topmost, find_own_hwnd, find_whatsapp_main_window, forward_mouse_click,
    forward_mouse_wheel, get_cursor_pos, get_double_click_time_ms, get_foreground_window,
    get_monitor_rect_for_window, get_open_windows, get_window_rect, get_window_title,
    is_auto_start_enabled, is_cursor_over_window, is_iconic, is_left_mouse_down,
    is_window_maximized, is_window_valid, is_window_visible, minimize_window, move_window_to,
    open_url, restore_cursor_hover, restore_window, set_auto_start, set_window_fullscreen_bounds,
    set_window_ghost, set_window_pos_size, set_window_size_only, start_global_keyboard_hook,
    toggle_maximize_window, GlobalKeyEvent, WindowItem, IS_SIMULATING_INPUT,
};

const APP_ICON_PNG: &[u8] = include_bytes!("../app_icon.png");
const RESIZE_BORDER: f32 = 7.0;
const TOP_RESIZE_BORDER: f32 = 5.0; // Borde superior fino en Normal para dejar casi toda la barra como zona de arrastre
const TITLEBAR_H: f32 = 36.0;
const TOOLBAR_WIDE_THRESHOLD: f32 = 780.0;
const TOOLBAR_H_WIDE: f32 = 46.0;
const TOOLBAR_H_STACKED: f32 = 86.0;
const NORMAL_FRAME_PAD: f32 = 10.0; // Margen/bisel retro visible entre borde de ventana y vídeo
const ZEN_HIDE_GRACE_MS: u64 = 450;

fn normal_toolbar_h(win_w: f32) -> f32 {
    if win_w >= TOOLBAR_WIDE_THRESHOLD {
        TOOLBAR_H_WIDE
    } else {
        TOOLBAR_H_STACKED
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    General,
    Shortcuts,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ResizeEdges {
    left: bool,
    right: bool,
    top: bool,
    bottom: bool,
}

impl ResizeEdges {
    fn any(self) -> bool {
        self.left || self.right || self.top || self.bottom
    }

    fn cursor(self) -> CursorIcon {
        match (self.left, self.right, self.top, self.bottom) {
            (true, _, true, _) | (_, true, _, true) => CursorIcon::ResizeNwSe,
            (_, true, true, _) | (true, _, _, true) => CursorIcon::ResizeNeSw,
            (true, _, _, _) | (_, true, _, _) => CursorIcon::ResizeHorizontal,
            _ => CursorIcon::ResizeVertical,
        }
    }
}

struct SharedCaptureState {
    target_hwnd: AtomicIsize,
    angle: AtomicI32,
    fps: AtomicU32,
    running: AtomicBool,
}

struct AlwaysRotateApp {
    config: AppConfig,
    my_hwnd: isize,
    windows_list: Vec<WindowItem>,
    window_icons: HashMap<isize, TextureHandle>,
    target_hwnd: isize,
    target_title: String,
    current_angle: i32,
    is_always_on_top: bool,
    is_interactive: bool,
    is_ghost_enabled: bool,
    ghosted_hwnd: isize,
    is_fill_mode: bool,
    view_state: ViewState,
    prev_view_state: ViewState,
    pre_fullscreen_rect: Option<(i32, i32, i32, i32)>,

    // Textura reutilizable (0 fugas de memoria)
    frame_texture: Option<TextureHandle>,
    logo_texture: Option<TextureHandle>,
    last_target_width: i32,
    last_target_height: i32,
    last_image_rect: Rect,
    last_image_uv: Rect,
    failed_capture_count: u32,
    status_message: String,

    // Captura asíncrona y atajos globales
    shared_capture: Arc<SharedCaptureState>,
    frame_rx: Receiver<CapturedFrame>,
    key_rx: Receiver<GlobalKeyEvent>,

    // UI estado
    show_window_dropdown: bool,
    dropdown_search: String,
    bubble_expanded: bool,
    bubble_pos: Option<Pos2>,
    bubble_drag_origin: Option<(Pos2, Pos2)>,
    bubble_last_rect: Rect,
    show_settings: bool,
    settings_tab: SettingsTab,
    recording_action_id: Option<String>,
    auto_start_enabled: bool,
    last_mouse_move: Instant,
    bubble_hovered: bool,
    zen_menu_visible: bool,
    zen_menu_last_seen: Instant,
    topmost_check_timer: Instant,
    last_applied_theme: String,
    last_applied_style: UiStyle,
    last_saved_size: (f32, f32),
    last_sync_instant: Instant,
    pending_sync_after_resize: bool,
    pending_repaint_frames: u8,

    // Control nativo de ventana (drag / resize Win32 directo sin soltarse al mover rápido)
    pending_click_pos: Option<Pos2>,
    last_left_click: Option<(Instant, Pos2, i32, i32)>,
    window_drag_origin: Option<(i32, i32, i32, i32)>,
    window_resize_origin: Option<(ResizeEdges, i32, i32, i32, i32, i32, i32)>,
}

fn setup_retro_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let mut candidate_paths = Vec::new();
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        candidate_paths.push(
            PathBuf::from(&local_app_data)
                .join("Microsoft")
                .join("Windows")
                .join("Fonts")
                .join("Monocraft.ttf"),
        );
    }
    candidate_paths.push(PathBuf::from(r"C:\Windows\Fonts\Monocraft.ttf"));

    // Solo insertamos Monocraft en Monospace para que el estilo Moderno pueda usar sans limpia (Proportional)
    for path in candidate_paths {
        if let Ok(bytes) = std::fs::read(&path) {
            fonts
                .font_data
                .insert("monocraft".to_owned(), FontData::from_owned(bytes));
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
                fam.insert(0, "monocraft".to_owned());
            }
            break;
        }
    }

    ctx.set_fonts(fonts);
}

fn ui_font(size: f32, modern: bool) -> egui::FontId {
    if modern {
        egui::FontId::proportional(size)
    } else {
        egui::FontId::monospace(size)
    }
}

fn ui_text(text: impl Into<String>, size: f32, modern: bool) -> RichText {
    if modern {
        RichText::new(text).size(size)
    } else {
        RichText::new(text).monospace().size(size)
    }
}

fn brighten(c: Color32, add: u8) -> Color32 {
    Color32::from_rgb(
        c.r().saturating_add(add),
        c.g().saturating_add(add),
        c.b().saturating_add(add),
    )
}

/// Colores semánticos de iconos para el estilo Moderno (morado oscuro + botones de colorines).
fn modern_icon_colors(
    icon: Icon,
    active: bool,
    hovered: bool,
    danger_hover: bool,
    theme: &ThemeDefinition,
) -> (Color32, Color32, Color32) {
    let base_bg = if hovered {
        brighten(theme.bg_surface, 14)
    } else {
        theme.bg_surface
    };

    if danger_hover {
        return if hovered {
            (
                Color32::from_rgb(225, 29, 72),
                Color32::from_rgb(251, 113, 133),
                Color32::WHITE,
            )
        } else {
            (
                Color32::from_rgb(56, 20, 30),
                Color32::from_rgb(190, 38, 72),
                Color32::from_rgb(253, 164, 175),
            )
        };
    }

    let (bg, border, fg) = match icon {
        Icon::Pin => {
            if active {
                (
                    Color32::from_rgb(54, 38, 10),
                    Color32::from_rgb(245, 158, 11),
                    Color32::from_rgb(251, 191, 36),
                )
            } else {
                (base_bg, theme.border, Color32::from_rgb(252, 211, 77))
            }
        }
        Icon::Interact => {
            if active {
                (
                    Color32::from_rgb(8, 50, 38),
                    Color32::from_rgb(16, 185, 129),
                    Color32::from_rgb(52, 211, 153),
                )
            } else {
                (base_bg, theme.border, Color32::from_rgb(110, 231, 183))
            }
        }
        Icon::Ghost => {
            if active {
                (
                    Color32::from_rgb(48, 24, 74),
                    Color32::from_rgb(168, 85, 247),
                    Color32::from_rgb(216, 180, 254),
                )
            } else {
                (base_bg, theme.border, Color32::from_rgb(203, 213, 225))
            }
        }
        Icon::Fit => (
            if hovered {
                Color32::from_rgb(14, 48, 66)
            } else {
                theme.bg_surface
            },
            if hovered {
                Color32::from_rgb(56, 189, 248)
            } else {
                theme.border
            },
            Color32::from_rgb(56, 189, 248),
        ),
        Icon::Fill => {
            if active {
                (
                    Color32::from_rgb(34, 54, 12),
                    Color32::from_rgb(132, 204, 22),
                    Color32::from_rgb(163, 230, 53),
                )
            } else {
                (base_bg, theme.border, Color32::from_rgb(163, 230, 53))
            }
        }
        Icon::ZenWindow => {
            if active {
                (
                    Color32::from_rgb(12, 46, 70),
                    Color32::from_rgb(56, 189, 248),
                    Color32::from_rgb(125, 211, 252),
                )
            } else {
                (base_bg, theme.border, Color32::from_rgb(186, 230, 253))
            }
        }
        Icon::Fullscreen | Icon::ExitFullscreen => {
            if active {
                (
                    Color32::from_rgb(38, 36, 86),
                    Color32::from_rgb(129, 140, 248),
                    Color32::from_rgb(248, 250, 252),
                )
            } else {
                (base_bg, theme.border, Color32::from_rgb(226, 232, 240))
            }
        }
        Icon::RotateCW | Icon::RotateCCW => (
            if hovered {
                Color32::from_rgb(42, 40, 88)
            } else {
                theme.bg_surface
            },
            if hovered {
                Color32::from_rgb(129, 140, 248)
            } else {
                theme.border
            },
            Color32::from_rgb(165, 180, 252),
        ),
        Icon::Refresh => (
            if hovered {
                Color32::from_rgb(28, 48, 80)
            } else {
                theme.bg_surface
            },
            if hovered {
                Color32::from_rgb(96, 165, 250)
            } else {
                theme.border
            },
            Color32::from_rgb(147, 197, 253),
        ),
        Icon::Settings => {
            if active || hovered {
                (
                    Color32::from_rgb(46, 28, 78),
                    Color32::from_rgb(168, 85, 247),
                    Color32::from_rgb(233, 213, 255),
                )
            } else {
                (base_bg, theme.border, Color32::from_rgb(192, 132, 252))
            }
        }
        Icon::BubbleMenu => {
            if active {
                (
                    Color32::from_rgb(38, 34, 82),
                    Color32::from_rgb(129, 140, 248),
                    Color32::from_rgb(199, 210, 254),
                )
            } else {
                (base_bg, theme.border, Color32::from_rgb(199, 210, 254))
            }
        }
        _ => {
            if active {
                (theme.accent, theme.border_hi, theme.accent_fg)
            } else {
                (base_bg, theme.border, theme.text_main)
            }
        }
    };

    if hovered && !active {
        (brighten(bg, 12), brighten(border, 38), brighten(fg, 16))
    } else if hovered && active {
        (brighten(bg, 14), brighten(border, 24), Color32::WHITE)
    } else {
        (bg, border, fg)
    }
}

fn apply_theme_visuals(ctx: &egui::Context, theme: &ThemeDefinition, ui_style: UiStyle) {
    let modern = ui_style == UiStyle::Modern;
    let w_round = if modern { 8.0 } else { 1.0 };
    let win_round = if modern { 12.0 } else { 2.0 };
    let mut style = (*ctx.style()).clone();
    style.visuals.dark_mode = true;
    style.visuals.panel_fill = theme.bg_panel;
    style.visuals.window_fill = theme.bg_panel;
    style.visuals.window_stroke = Stroke::new(if modern { 1.5_f32 } else { 1.0_f32 }, theme.border_hi);
    style.visuals.window_rounding = Rounding::same(win_round);
    style.visuals.menu_rounding = Rounding::same(win_round);
    style.visuals.extreme_bg_color = theme.bg_void;
    style.visuals.faint_bg_color = theme.bg_panel;
    style.visuals.override_text_color = Some(theme.text_main);
    style.visuals.selection.bg_fill = theme.accent;
    style.visuals.selection.stroke = Stroke::new(1.0_f32, theme.accent_fg);
    style.visuals.window_shadow = egui::epaint::Shadow {
        offset: Vec2::new(0.0, if modern { 6.0 } else { 4.0 }),
        blur: if modern { 18.0 } else { 10.0 },
        spread: 0.0,
        color: Color32::from_rgba_unmultiplied(0, 0, 0, if modern { 195 } else { 175 }),
    };

    style.visuals.widgets.noninteractive.bg_fill = theme.bg_panel;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, theme.border);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, theme.text_main);
    style.visuals.widgets.noninteractive.rounding = Rounding::same(w_round);

    style.visuals.widgets.inactive.bg_fill = theme.bg_surface;
    style.visuals.widgets.inactive.weak_bg_fill = theme.bg_surface;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, theme.border);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, theme.text_main);
    style.visuals.widgets.inactive.rounding = Rounding::same(w_round);

    style.visuals.widgets.hovered.bg_fill = theme.bg_hover;
    style.visuals.widgets.hovered.weak_bg_fill = theme.bg_hover;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, theme.border_hi);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, theme.text_main);
    style.visuals.widgets.hovered.rounding = Rounding::same(w_round);
    style.visuals.widgets.hovered.expansion = 0.0;

    style.visuals.widgets.active.bg_fill = theme.accent;
    style.visuals.widgets.active.weak_bg_fill = theme.accent;
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, theme.accent);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, theme.accent_fg);
    style.visuals.widgets.active.rounding = Rounding::same(w_round);
    style.visuals.widgets.active.expansion = 0.0;

    // Scrollbar SIEMPRE visible, claro y cómodo de agarrar
    style.spacing.scroll = egui::style::ScrollStyle {
        floating: false,
        bar_width: 10.0,
        handle_min_length: 30.0,
        bar_inner_margin: 2.0,
        bar_outer_margin: 2.0,
        floating_width: 8.0,
        floating_allocated_width: 10.0,
        foreground_color: false,
        dormant_background_opacity: 0.9,
        active_background_opacity: 1.0,
        interact_background_opacity: 1.0,
        dormant_handle_opacity: 0.85,
        active_handle_opacity: 1.0,
        interact_handle_opacity: 1.0,
    };

    ctx.set_style(style);
}

impl AlwaysRotateApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_retro_fonts(&cc.egui_ctx);
        let dbl_s = (get_double_click_time_ms() as f64 / 1000.0).clamp(0.3, 0.8);
        cc.egui_ctx.options_mut(|o| {
            o.input_options.max_double_click_delay = dbl_s;
        });
        let config = AppConfig::load();
        let initial_theme = get_theme(&config.theme);
        apply_theme_visuals(&cc.egui_ctx, initial_theme, config.ui_style);

        let current_angle = if config.remember_state {
            config.last_angle
        } else {
            90
        };
        let target_fps = config.target_fps;

        let shared_capture = Arc::new(SharedCaptureState {
            target_hwnd: AtomicIsize::new(0),
            angle: AtomicI32::new(current_angle),
            fps: AtomicU32::new(target_fps),
            running: AtomicBool::new(true),
        });

        let (frame_tx, frame_rx) = bounded::<CapturedFrame>(1);
        let shared_clone = Arc::clone(&shared_capture);
        let ctx_clone = cc.egui_ctx.clone();

        std::thread::spawn(move || {
            while shared_clone.running.load(Ordering::Relaxed) {
                let hwnd = shared_clone.target_hwnd.load(Ordering::Relaxed);
                let angle = shared_clone.angle.load(Ordering::Relaxed);
                let fps = shared_clone.fps.load(Ordering::Relaxed).max(15);
                let frame_duration = Duration::from_micros(1_000_000 / fps as u64);
                let start = Instant::now();

                if hwnd != 0 {
                    if let Some(frame) = capture_window(hwnd, angle) {
                        let _ = frame_tx.try_send(frame);
                        ctx_clone.request_repaint();
                    }
                }

                let elapsed = start.elapsed();
                if elapsed < frame_duration {
                    std::thread::sleep(frame_duration - elapsed);
                } else {
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
        });

        let (key_tx, key_rx) = bounded::<GlobalKeyEvent>(32);
        let key_ctx = cc.egui_ctx.clone();
        start_global_keyboard_hook(key_tx, move || {
            key_ctx.request_repaint();
        });

        let logo_texture = image::load_from_memory(APP_ICON_PNG).ok().map(|img| {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_img = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            cc.egui_ctx
                .load_texture("app_logo", color_img, TextureOptions::LINEAR)
        });

        let my_hwnd = cc
            .window_handle()
            .ok()
            .and_then(|wh| match wh.as_raw() {
                RawWindowHandle::Win32(h) => Some(h.hwnd.get() as isize),
                _ => None,
            })
            .unwrap_or(0);

        let last_applied_theme = config.theme.clone();
        let last_applied_style = config.ui_style;
        let mut app = Self {
            last_saved_size: (config.window_width, config.window_height),
            config,
            my_hwnd,
            windows_list: Vec::new(),
            window_icons: HashMap::new(),
            target_hwnd: 0,
            target_title: String::new(),
            current_angle,
            is_always_on_top: true,
            is_interactive: true,
            is_ghost_enabled: false,
            ghosted_hwnd: 0,
            is_fill_mode: false,
            view_state: ViewState::Normal,
            prev_view_state: ViewState::Normal,
            pre_fullscreen_rect: None,
            frame_texture: None,
            logo_texture,
            last_target_width: 0,
            last_target_height: 0,
            last_image_rect: Rect::NOTHING,
            last_image_uv: Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            failed_capture_count: 0,
            status_message: "ELIGE UNA VENTANA ARRIBA".to_string(),
            shared_capture,
            frame_rx,
            key_rx,
            show_window_dropdown: false,
            dropdown_search: String::new(),
            // Desplegada por defecto para ver todos los controles grandes desde el inicio
            bubble_expanded: true,
            bubble_pos: None,
            bubble_drag_origin: None,
            bubble_last_rect: Rect::NOTHING,
            show_settings: false,
            settings_tab: SettingsTab::General,
            recording_action_id: None,
            auto_start_enabled: is_auto_start_enabled(),
            last_mouse_move: Instant::now(),
            bubble_hovered: false,
            zen_menu_visible: false,
            zen_menu_last_seen: Instant::now() - Duration::from_secs(10),
            topmost_check_timer: Instant::now(),
            last_applied_theme,
            last_applied_style,
            last_sync_instant: Instant::now(),
            pending_sync_after_resize: false,
            pending_repaint_frames: 4,
            pending_click_pos: None,
            last_left_click: None,
            window_drag_origin: None,
            window_resize_origin: None,
        };

        app.refresh_windows_list(&cc.egui_ctx);
        app.select_initial_window();
        app
    }

    fn begin_window_drag(&mut self) {
        if self.window_drag_origin.is_some()
            || self.window_resize_origin.is_some()
            || self.bubble_drag_origin.is_some()
            || self.my_hwnd == 0
            || self.view_state == ViewState::Fullscreen
        {
            return;
        }
        if let (Some((cx, cy)), Some((wx, wy, _, _))) =
            (get_cursor_pos(), get_window_rect(self.my_hwnd))
        {
            self.window_drag_origin = Some((cx, cy, wx, wy));
        }
    }

    fn ensure_my_hwnd(&mut self) {
        if self.my_hwnd == 0 {
            self.my_hwnd = find_own_hwnd();
            if self.my_hwnd != 0 && self.is_always_on_top {
                enforce_topmost(self.my_hwnd, true);
            }
        }
    }

    fn refresh_windows_list(&mut self, ctx: &egui::Context) {
        self.windows_list = get_open_windows(self.my_hwnd);
        let live_handles: std::collections::HashSet<isize> =
            self.windows_list.iter().map(|w| w.handle).collect();
        self.window_icons.retain(|h, _| live_handles.contains(h));

        for item in &self.windows_list {
            if let Some((w, h, ref rgba)) = item.icon_rgba {
                if !self.window_icons.contains_key(&item.handle) {
                    let img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba);
                    let tex = ctx.load_texture(
                        format!("win_ico_{}", item.handle),
                        img,
                        TextureOptions::LINEAR,
                    );
                    self.window_icons.insert(item.handle, tex);
                }
            }
        }
    }

    fn select_initial_window(&mut self) {
        if self.config.remember_state && !self.config.last_target.is_empty() {
            let needle = self.config.last_target.to_lowercase();
            if let Some(found) = self
                .windows_list
                .iter()
                .find(|w| w.title.to_lowercase().contains(&needle))
                .cloned()
            {
                self.set_target(found.handle, Some(found.title));
                return;
            }
        }

        if let Some(wa) = self
            .windows_list
            .iter()
            .find(|w| {
                w.process_name.eq_ignore_ascii_case("WhatsApp")
                    || w.title.to_lowercase().contains("whatsapp")
            })
            .cloned()
        {
            self.set_target(wa.handle, Some(wa.title));
        }
    }

    fn set_target(&mut self, hwnd: isize, known_title: Option<String>) {
        if self.ghosted_hwnd != 0 && self.ghosted_hwnd != hwnd {
            set_window_ghost(self.ghosted_hwnd, false);
            self.ghosted_hwnd = 0;
        }

        self.target_hwnd = hwnd;
        self.failed_capture_count = 0;
        self.shared_capture.target_hwnd.store(hwnd, Ordering::Relaxed);

        if hwnd == 0 {
            self.target_title.clear();
            self.frame_texture = None;
            return;
        }

        let title = known_title.unwrap_or_else(|| get_window_title(hwnd));
        self.target_title = if title.is_empty() {
            "Ventana".to_string()
        } else {
            title
        };

        if self.is_ghost_enabled {
            set_window_ghost(hwnd, true);
            self.ghosted_hwnd = hwnd;
        }

        self.config.last_target = self.target_title.clone();
        self.save_config();
    }

    fn apply_angle(&mut self, angle: i32) {
        let norm = ((angle % 360) + 360) % 360;
        self.current_angle = norm;
        self.shared_capture.angle.store(norm, Ordering::Relaxed);
        self.config.last_angle = norm;
        self.save_config();
    }

    fn toggle_pin(&mut self, ctx: &egui::Context) {
        self.is_always_on_top = !self.is_always_on_top;
        let level = if self.is_always_on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
        if self.my_hwnd != 0 {
            enforce_topmost(self.my_hwnd, self.is_always_on_top);
        }
    }

    fn toggle_ghost(&mut self) {
        self.is_ghost_enabled = !self.is_ghost_enabled;
        if self.is_ghost_enabled {
            if self.target_hwnd != 0 {
                set_window_ghost(self.target_hwnd, true);
                self.ghosted_hwnd = self.target_hwnd;
            }
        } else if self.ghosted_hwnd != 0 {
            set_window_ghost(self.ghosted_hwnd, false);
            self.ghosted_hwnd = 0;
        }
    }

    fn set_view_state(&mut self, target: ViewState, ctx: &egui::Context) {
        if self.view_state == target {
            return;
        }

        self.show_window_dropdown = false;
        self.window_drag_origin = None;
        self.window_resize_origin = None;
        self.bubble_drag_origin = None;
        self.pending_click_pos = None;
        // Re-anclar la burbuja a una esquina segura al cambiar de modo
        self.bubble_pos = None;

        if self.view_state == ViewState::Fullscreen {
            if is_window_maximized(self.my_hwnd) {
                restore_window(self.my_hwnd);
            }
            if let Some((l, t, r, b)) = self.pre_fullscreen_rect.take() {
                let w = (r - l).max(200);
                let h = (b - t).max(200);
                let ppp = ctx.pixels_per_point().max(1.0);
                set_window_pos_size(self.my_hwnd, l, t, w, h);
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(
                    l as f32 / ppp,
                    t as f32 / ppp,
                )));
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(
                    w as f32 / ppp,
                    h as f32 / ppp,
                )));
            }
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
        }

        match target {
            ViewState::Normal => {
                ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(Vec2::new(460.0, 300.0)));
                if let Some((l, t, r, b)) = get_window_rect(self.my_hwnd) {
                    let w = r - l;
                    let h = b - t;
                    if w < 460 || h < 300 {
                        let nw = w.max(460);
                        let nh = h.max(300);
                        let ppp = ctx.pixels_per_point().max(1.0);
                        set_window_size_only(self.my_hwnd, nw, nh);
                        ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(
                            nw as f32 / ppp,
                            nh as f32 / ppp,
                        )));
                    }
                }
            }
            ViewState::WindowZen => {
                ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(Vec2::new(200.0, 200.0)));
            }
            ViewState::Fullscreen => {
                self.prev_view_state = self.view_state;
                self.pre_fullscreen_rect = get_window_rect(self.my_hwnd);
                if let Some((ml, mt, mr, mb)) = get_monitor_rect_for_window(self.my_hwnd) {
                    let mw = mr - ml;
                    let mh = mb - mt;
                    let ppp = ctx.pixels_per_point().max(1.0);
                    set_window_fullscreen_bounds(
                        self.my_hwnd,
                        ml,
                        mt,
                        mw,
                        mh,
                        self.is_always_on_top,
                    );
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(
                        ml as f32 / ppp,
                        mt as f32 / ppp,
                    )));
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(
                        mw as f32 / ppp,
                        mh as f32 / ppp,
                    )));
                } else {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
                }
            }
        }

        self.view_state = target;
        self.last_mouse_move = Instant::now();
        self.zen_menu_visible = false;
        self.zen_menu_last_seen = Instant::now() - Duration::from_secs(10);
        self.bubble_hovered = false;
        self.pending_repaint_frames = 8;
        if self.my_hwnd != 0 {
            enforce_topmost(self.my_hwnd, self.is_always_on_top);
        }
        ctx.request_repaint();
    }

    fn auto_fit_window_to_target(&self) {
        if self.my_hwnd == 0 || self.last_target_width <= 0 || self.last_target_height <= 0 {
            return;
        }
        let rotated = self.current_angle == 90 || self.current_angle == 270;
        let src_w = if rotated {
            self.last_target_height
        } else {
            self.last_target_width
        } as f32;
        let src_h = if rotated {
            self.last_target_width
        } else {
            self.last_target_height
        } as f32;
        let aspect = src_w / src_h.max(1.0);

        if let Some((l, t, _r, b)) = get_window_rect(self.my_hwnd) {
            let cur_h = (b - t) as f32;
            let (ml, mt, mr, mb) =
                get_monitor_rect_for_window(self.my_hwnd).unwrap_or((0, 0, 1920, 1080));
            let max_w = ((mr - ml) as f32) * 0.94;
            let max_h = ((mb - mt) as f32) * 0.94;

            if self.view_state == ViewState::WindowZen {
                let mut new_w = cur_h * aspect;
                let mut new_h = cur_h;
                if new_w < 200.0 {
                    new_w = 200.0;
                    new_h = (new_w / aspect).max(200.0);
                }
                if new_w > max_w {
                    new_w = max_w;
                    new_h = (new_w / aspect).min(max_h);
                }
                set_window_pos_size(self.my_hwnd, l, t, new_w as i32, new_h as i32);
            } else if self.view_state == ViewState::Normal {
                let cur_w = (_r - l) as f32;
                let chrome_h = TITLEBAR_H + normal_toolbar_h(cur_w) + NORMAL_FRAME_PAD;
                let pad_x = NORMAL_FRAME_PAD * 2.0;
                let avail_h = (cur_h - chrome_h).max(200.0);
                let new_w = (avail_h * aspect + pad_x).clamp(460.0, max_w);
                set_window_pos_size(self.my_hwnd, l, t, new_w as i32, cur_h.max(300.0) as i32);
            }
        }
    }

    fn sync_target_window_size(&self) {
        if !self.config.sync_target_size
            || self.target_hwnd == 0
            || !is_window_valid(self.target_hwnd)
        {
            return;
        }
        let Some((l, t, r, b)) = get_window_rect(self.my_hwnd) else {
            return;
        };
        let cur_w = (r - l).max(1);
        let cur_h = (b - t).max(1);
        let rotated = self.current_angle == 90 || self.current_angle == 270;
        let new_w = if rotated { cur_h } else { cur_w };
        let new_h = if rotated { cur_w } else { cur_h };

        if new_w >= 200 && new_h >= 200 {
            set_window_size_only(self.target_hwnd, new_w, new_h);
        }
    }

    fn handle_target_window_closed(&mut self, ctx: &egui::Context) {
        if self.ghosted_hwnd != 0 {
            set_window_ghost(self.ghosted_hwnd, false);
            self.ghosted_hwnd = 0;
        }

        match self.config.on_target_close_action {
            OnTargetCloseAction::CloseApp => {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            OnTargetCloseAction::SwitchToParent => {
                let prev = self.target_hwnd;
                if let Some(wa_hwnd) = find_whatsapp_main_window(prev, self.my_hwnd) {
                    self.refresh_windows_list(ctx);
                    self.set_target(wa_hwnd, None);
                } else {
                    self.reset_to_placeholder("VENTANA CERRADA (SIN WHATSAPP)");
                }
            }
            OnTargetCloseAction::Placeholder => {
                self.reset_to_placeholder("LA VENTANA SELECCIONADA SE CERRO");
            }
        }
    }

    fn reset_to_placeholder(&mut self, msg: &str) {
        self.target_hwnd = 0;
        self.shared_capture.target_hwnd.store(0, Ordering::Relaxed);
        self.target_title.clear();
        self.frame_texture = None;
        self.last_target_width = 0;
        self.last_target_height = 0;
        self.failed_capture_count = 0;
        self.status_message = msg.to_string();
    }

    fn save_config(&self) {
        self.config.save();
    }

    fn process_global_shortcuts(&mut self, ctx: &egui::Context) -> bool {
        let mut esc_handled = false;
        while let Ok(ev) = self.key_rx.try_recv() {
            if let Some(action_id) = self.recording_action_id.take() {
                if ev.vk_code == 0x1B {
                    esc_handled = true;
                    continue;
                }
                let text = format_key_string(ev.ctrl, ev.alt, ev.shift, ev.vk_code);
                if let Some(sc) = self.config.shortcuts.get_mut(&action_id) {
                    sc.ctrl = ev.ctrl;
                    sc.alt = ev.alt;
                    sc.shift = ev.shift;
                    sc.vk_code = ev.vk_code;
                    sc.display_text = text;
                }
                self.save_config();
                continue;
            }

            if ev.vk_code == 0x1B && get_foreground_window() == self.my_hwnd {
                esc_handled = true;
                if self.show_settings {
                    self.show_settings = false;
                    continue;
                }
                if self.show_window_dropdown {
                    self.show_window_dropdown = false;
                    continue;
                }
                if self.view_state != ViewState::Normal {
                    self.set_view_state(ViewState::Normal, ctx);
                    continue;
                }
            }

            let matched_id = self
                .config
                .shortcuts
                .iter()
                .find(|(_, sc)| sc.matches(ev.ctrl, ev.alt, ev.shift, ev.vk_code))
                .map(|(id, _)| id.clone());

            if let Some(id) = matched_id {
                match id.as_str() {
                    "Capture" => {
                        let fg = get_foreground_window();
                        if fg != 0 && fg != self.my_hwnd {
                            self.refresh_windows_list(ctx);
                            self.set_target(fg, None);
                        }
                    }
                    "RotateCW" => self.apply_angle(self.current_angle + 90),
                    "RotateCCW" => self.apply_angle(self.current_angle - 90),
                    "ZenMode" => {
                        let next = if self.view_state == ViewState::WindowZen {
                            ViewState::Normal
                        } else {
                            ViewState::WindowZen
                        };
                        self.set_view_state(next, ctx);
                    }
                    "Fullscreen" => {
                        let next = if self.view_state == ViewState::Fullscreen {
                            self.prev_view_state
                        } else {
                            ViewState::Fullscreen
                        };
                        self.set_view_state(next, ctx);
                    }
                    "Ghost" => self.toggle_ghost(),
                    "Pin" => self.toggle_pin(ctx),
                    "Interact" => self.is_interactive = !self.is_interactive,
                    _ => {}
                }
            }
        }
        esc_handled
    }

    fn detect_resize_edges(screen_rect: Rect, pos: Pos2, is_normal: bool) -> ResizeEdges {
        let top_border = if is_normal {
            TOP_RESIZE_BORDER
        } else {
            RESIZE_BORDER
        };
        ResizeEdges {
            left: pos.x <= screen_rect.left() + RESIZE_BORDER,
            right: pos.x >= screen_rect.right() - RESIZE_BORDER,
            top: pos.y <= screen_rect.top() + top_border,
            bottom: pos.y >= screen_rect.bottom() - RESIZE_BORDER,
        }
    }

    /// Redimensionado Win32 directo. Nunca interrumpe un drag de ventana o burbuja en curso.
    fn handle_border_resize(&mut self, ctx: &egui::Context) -> bool {
        if self.view_state == ViewState::Fullscreen
            || self.my_hwnd == 0
            || self.window_drag_origin.is_some()
            || self.bubble_drag_origin.is_some()
            || is_window_maximized(self.my_hwnd)
        {
            return false;
        }

        if let Some((edges, cx0, cy0, l0, t0, r0, b0)) = self.window_resize_origin {
            ctx.set_cursor_icon(edges.cursor());
            if is_left_mouse_down() {
                if let Some((cx, cy)) = get_cursor_pos() {
                    let dx = cx - cx0;
                    let dy = cy - cy0;
                    let (min_w, min_h) = if self.view_state == ViewState::WindowZen {
                        (200, 200)
                    } else {
                        (460, 300)
                    };

                    let mut l = l0;
                    let mut t = t0;
                    let mut r = r0;
                    let mut b = b0;

                    if edges.left {
                        l = (l0 + dx).min(r0 - min_w);
                    }
                    if edges.right {
                        r = (r0 + dx).max(l0 + min_w);
                    }
                    if edges.top {
                        t = (t0 + dy).min(b0 - min_h);
                    }
                    if edges.bottom {
                        b = (b0 + dy).max(t0 + min_h);
                    }

                    set_window_pos_size(self.my_hwnd, l, t, r - l, b - t);

                    if self.view_state == ViewState::WindowZen
                        && self.config.sync_target_size
                        && self.last_sync_instant.elapsed() >= Duration::from_millis(35)
                    {
                        self.last_sync_instant = Instant::now();
                        self.sync_target_window_size();
                    }
                    self.pending_sync_after_resize = self.view_state == ViewState::WindowZen;
                    ctx.request_repaint();
                }
                return true;
            } else {
                self.window_resize_origin = None;
                if self.pending_sync_after_resize {
                    self.pending_sync_after_resize = false;
                    self.sync_target_window_size();
                }
                return false;
            }
        }

        let screen_rect = ctx.screen_rect();
        if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
            let edges = Self::detect_resize_edges(
                screen_rect,
                pos,
                self.view_state == ViewState::Normal,
            );
            if edges.any() {
                ctx.set_cursor_icon(edges.cursor());
                if ctx.input(|i| i.pointer.primary_pressed()) {
                    if let (Some((cx, cy)), Some((l, t, r, b))) =
                        (get_cursor_pos(), get_window_rect(self.my_hwnd))
                    {
                        self.window_drag_origin = None;
                        self.pending_click_pos = None;
                        self.window_resize_origin = Some((edges, cx, cy, l, t, r, b));
                        ctx.request_repaint();
                        return true;
                    }
                }
                return true;
            }
        }
        false
    }

    fn calculate_target_coordinates(&self, click_pos: Pos2) -> Option<(i32, i32)> {
        if self.target_hwnd == 0
            || self.last_target_width <= 0
            || self.last_target_height <= 0
            || self.last_image_rect == Rect::NOTHING
        {
            return None;
        }
        let rect = self.last_image_rect;
        if !rect.contains(click_pos) {
            return None;
        }

        let frac_x = ((click_pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        let frac_y = ((click_pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0);

        let uv = self.last_image_uv;
        let u = (uv.left() + frac_x * uv.width()).clamp(0.0, 1.0);
        let v = (uv.top() + frac_y * uv.height()).clamp(0.0, 1.0);

        let tw = self.last_target_width as f32;
        let th = self.last_target_height as f32;

        let (tx, ty) = match self.current_angle {
            90 => ((v * tw) as i32, ((1.0 - u) * th) as i32),
            180 => (((1.0 - u) * tw) as i32, ((1.0 - v) * th) as i32),
            270 => (((1.0 - v) * tw) as i32, (u * th) as i32),
            _ => ((u * tw) as i32, (v * th) as i32),
        };
        Some((tx, ty))
    }

    fn icon_btn(
        ui: &mut egui::Ui,
        icon: Icon,
        size: Vec2,
        icon_size: f32,
        active: bool,
        danger_hover: bool,
        tooltip: &str,
        theme: &ThemeDefinition,
        modern: bool,
    ) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let hovered = resp.hovered();
        let (bg, border, fg) = if modern {
            modern_icon_colors(icon, active, hovered, danger_hover, theme)
        } else {
            let bg = if hovered && danger_hover {
                Color32::from_rgb(208, 36, 46)
            } else if active {
                if hovered {
                    theme.text_main
                } else {
                    theme.accent
                }
            } else if hovered {
                theme.bg_hover
            } else {
                theme.bg_surface
            };
            let border = if hovered && danger_hover {
                Color32::from_rgb(255, 115, 115)
            } else if active {
                theme.accent
            } else if hovered {
                theme.border_hi
            } else {
                theme.border
            };
            let fg = if hovered && danger_hover {
                Color32::WHITE
            } else if active {
                theme.accent_fg
            } else {
                theme.text_main
            };
            (bg, border, fg)
        };

        let rounding = if modern {
            Rounding::same(size.y * 0.5)
        } else {
            Rounding::same(1.0)
        };
        let painter = ui.painter();
        painter.rect(rect, rounding, bg, Stroke::new(if modern { 1.2_f32 } else { 1.0_f32 }, border));
        icons::draw_styled(painter, rect, icon, icon_size, fg, bg, modern);
        resp.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tooltip)
    }

    fn caption_icon_btn(
        ui: &mut egui::Ui,
        icon: Icon,
        danger_hover: bool,
        tooltip: &str,
        theme: &ThemeDefinition,
        modern: bool,
    ) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(36.0, 26.0), Sense::click());
        let hovered = resp.hovered();
        let bg = if hovered {
            if danger_hover {
                Color32::from_rgb(225, 29, 72)
            } else {
                theme.bg_hover
            }
        } else {
            theme.bg_panel
        };
        let fg = if hovered && danger_hover {
            Color32::WHITE
        } else {
            theme.text_main
        };
        let b_col = if hovered && danger_hover {
            Color32::from_rgb(251, 113, 133)
        } else if hovered {
            theme.border_hi
        } else {
            theme.border
        };

        let rounding = if modern {
            Rounding::same(7.0)
        } else {
            Rounding::same(1.0)
        };
        let painter = ui.painter();
        painter.rect(rect, rounding, bg, Stroke::new(1.0_f32, b_col));
        icons::draw_styled(painter, rect, icon, 12.5, fg, bg, modern);
        resp.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tooltip)
    }

    fn retro_btn(
        ui: &mut egui::Ui,
        label: &str,
        font_size: f32,
        active: bool,
        theme: &ThemeDefinition,
        size: Vec2,
        modern: bool,
    ) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let hovered = resp.hovered();
        let is_angle_pill = modern && label.ends_with('°');
        let (bg, border, fg) = if is_angle_pill {
            if hovered {
                (
                    Color32::from_rgb(48, 46, 102),
                    Color32::from_rgb(129, 140, 248),
                    Color32::WHITE,
                )
            } else {
                (
                    Color32::from_rgb(34, 32, 76),
                    Color32::from_rgb(99, 102, 241),
                    Color32::from_rgb(199, 210, 254),
                )
            }
        } else {
            let bg = if active {
                theme.accent
            } else if hovered {
                theme.bg_hover
            } else {
                theme.bg_surface
            };
            let border = if active {
                theme.border_hi
            } else if hovered {
                theme.border_hi
            } else {
                theme.border
            };
            let fg = if active {
                theme.accent_fg
            } else {
                theme.text_main
            };
            (bg, border, fg)
        };

        let rounding = if is_angle_pill {
            Rounding::same(size.y * 0.5)
        } else if modern {
            Rounding::same(7.0)
        } else {
            Rounding::same(1.0)
        };
        let painter = ui.painter();
        painter.rect(rect, rounding, bg, Stroke::new(if modern && (active || is_angle_pill) { 1.3_f32 } else { 1.0_f32 }, border));
        let galley = painter.layout_no_wrap(label.to_string(), ui_font(font_size, modern), fg);
        painter.galley(
            Pos2::new(
                rect.center().x - galley.size().x * 0.5,
                rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            fg,
        );
        resp.on_hover_cursor(CursorIcon::PointingHand)
    }

    fn retro_checkbox(
        ui: &mut egui::Ui,
        checked: &mut bool,
        label: &str,
        theme: &ThemeDefinition,
        modern: bool,
    ) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            let (box_rect, box_resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
            let hovered = box_resp.hovered();
            let painter = ui.painter();
            painter.rect(
                box_rect,
                Rounding::same(if modern { 5.0 } else { 1.0 }),
                if *checked {
                    if modern { theme.accent } else { theme.bg_surface }
                } else {
                    theme.bg_void
                },
                Stroke::new(
                    1.0_f32,
                    if hovered || *checked {
                        theme.border_hi
                    } else {
                        theme.border
                    },
                ),
            );
            if *checked {
                icons::draw_styled(
                    painter,
                    box_rect,
                    Icon::Close,
                    12.0,
                    if modern { theme.accent_fg } else { theme.accent },
                    theme.bg_surface,
                    modern,
                );
            }
            let lbl_resp = ui
                .add(
                    egui::Label::new(
                        ui_text(label, 12.0, modern).color(if *checked {
                            theme.text_main
                        } else {
                            theme.text_dim
                        }),
                    )
                    .sense(Sense::click()),
                )
                .on_hover_cursor(CursorIcon::PointingHand);
            if box_resp.on_hover_cursor(CursorIcon::PointingHand).clicked() || lbl_resp.clicked() {
                *checked = !*checked;
                changed = true;
            }
        });
        changed
    }

    fn retro_radio(
        ui: &mut egui::Ui,
        selected: bool,
        label: &str,
        theme: &ThemeDefinition,
        modern: bool,
    ) -> bool {
        let mut clicked = false;
        ui.horizontal(|ui| {
            let (c_rect, c_resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
            let hovered = c_resp.hovered();
            let painter = ui.painter();
            let center = c_rect.center();
            painter.circle(
                center,
                7.5,
                theme.bg_void,
                Stroke::new(
                    1.0_f32,
                    if selected || hovered {
                        theme.border_hi
                    } else {
                        theme.border
                    },
                ),
            );
            if selected {
                painter.circle_filled(center, 4.0, theme.accent);
            }
            let lbl_resp = ui
                .add(
                    egui::Label::new(
                        ui_text(label, 12.0, modern).color(if selected {
                            theme.text_main
                        } else {
                            theme.text_dim
                        }),
                    )
                    .sense(Sense::click()),
                )
                .on_hover_cursor(CursorIcon::PointingHand);
            if c_resp.on_hover_cursor(CursorIcon::PointingHand).clicked() || lbl_resp.clicked() {
                clicked = true;
            }
        });
        clicked
    }

    fn retro_toggle_row(
        ui: &mut egui::Ui,
        label: &str,
        value: &mut bool,
        theme: &ThemeDefinition,
        modern: bool,
    ) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(ui_text(label, 12.0, modern).color(theme.text_main));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(78.0, 24.0), Sense::click());
                let painter = ui.painter();
                painter.rect(
                    rect,
                    Rounding::same(if modern { 12.0 } else { 1.0 }),
                    theme.bg_void,
                    Stroke::new(
                        1.0_f32,
                        if resp.hovered() {
                            theme.border_hi
                        } else {
                            theme.border
                        },
                    ),
                );
                let half_w = rect.width() * 0.5;
                let off_rect =
                    Rect::from_min_max(rect.left_top(), Pos2::new(rect.left() + half_w, rect.bottom()));
                let on_rect =
                    Rect::from_min_max(Pos2::new(rect.left() + half_w, rect.top()), rect.right_bottom());

                let (active_rect, txt_off_col, txt_on_col) = if *value {
                    (on_rect.shrink(2.0), theme.text_dim, theme.accent_fg)
                } else {
                    (off_rect.shrink(2.0), theme.accent_fg, theme.text_dim)
                };
                painter.rect_filled(
                    active_rect,
                    Rounding::same(if modern { 10.0 } else { 0.0 }),
                    if *value {
                        theme.accent
                    } else if modern {
                        Color32::from_rgb(54, 54, 86)
                    } else {
                        theme.border_hi
                    },
                );
                let txt_off_col = if !*value && modern {
                    theme.text_main
                } else {
                    txt_off_col
                };

                let g_off = painter.layout_no_wrap("OFF".to_string(), ui_font(10.5, modern), txt_off_col);
                painter.galley(
                    Pos2::new(
                        off_rect.center().x - g_off.size().x * 0.5,
                        off_rect.center().y - g_off.size().y * 0.5,
                    ),
                    g_off,
                    txt_off_col,
                );
                let g_on = painter.layout_no_wrap("ON".to_string(), ui_font(10.5, modern), txt_on_col);
                painter.galley(
                    Pos2::new(
                        on_rect.center().x - g_on.size().x * 0.5,
                        on_rect.center().y - g_on.size().y * 0.5,
                    ),
                    g_on,
                    txt_on_col,
                );

                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    *value = !*value;
                    changed = true;
                }
            });
        });
        changed
    }

    /// Cabecera de ventana normal de 2 filas:
    /// 1) Barra de título clásica (`TITLEBAR_H`) arrastrable en todo su ancho + botones Min/Max/Cerrar.
    /// 2) Barra de selector amplia (`TOOLBAR_H`) con icono real, Actualizar y Ajustes.
    fn render_top_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, over_resize_border: bool) {
        let theme = get_theme(&self.config.theme).clone();
        let modern = self.config.ui_style == UiStyle::Modern;
        let mut dropdown_anchor = Rect::NOTHING;
        ui.spacing_mut().item_spacing.y = 0.0;

        // ── FILA 1: Barra de título clásica arrastrable ─────────────────────
        let full_w = ui.available_width();
        let (title_rect, _) =
            ui.allocate_exact_size(Vec2::new(full_w, TITLEBAR_H), Sense::hover());

        ui.painter()
            .rect_filled(title_rect, Rounding::ZERO, theme.bg_surface);
        ui.painter().line_segment(
            [
                Pos2::new(title_rect.left(), title_rect.bottom() - 0.5),
                Pos2::new(title_rect.right(), title_rect.bottom() - 0.5),
            ],
            Stroke::new(1.0_f32, theme.border_hi),
        );

        let caption_group_w = 128.0; // [36][36][36] + márgenes
        let drag_right = (title_rect.right() - caption_group_w).max(title_rect.left() + 60.0);
        let drag_top = title_rect.top() + if over_resize_border { TOP_RESIZE_BORDER } else { 2.0 };
        let drag_rect = Rect::from_min_max(
            Pos2::new(title_rect.left() + 2.0, drag_top),
            Pos2::new(drag_right, title_rect.bottom() - 1.0),
        );

        // Área de arrastre a todo lo ancho de la barra de título (excepto los 3 botones derechos)
        let title_drag_resp = ui.interact(
            drag_rect,
            ui.id().with("classic_titlebar_drag"),
            Sense::click_and_drag(),
        );
        if !over_resize_border && self.window_drag_origin.is_some() {
            ctx.set_cursor_icon(CursorIcon::Grabbing);
        } else if !over_resize_border && title_drag_resp.hovered() {
            ctx.set_cursor_icon(CursorIcon::Grab);
        }
        if !over_resize_border && title_drag_resp.double_clicked() {
            self.window_drag_origin = None;
            toggle_maximize_window(self.my_hwnd);
        } else if !over_resize_border && title_drag_resp.is_pointer_button_down_on() {
            self.show_window_dropdown = false;
            self.begin_window_drag();
        }

        // Logo + título retro dentro de la barra de título (todo el resto queda libre para agarrar)
        let logo_rect = Rect::from_min_size(
            Pos2::new(title_rect.left() + NORMAL_FRAME_PAD, title_rect.center().y - 9.0),
            Vec2::splat(18.0),
        );
        if let Some(logo) = &self.logo_texture {
            ui.painter().image(
                logo.id(),
                logo_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        let title_galley = ui.painter().layout_no_wrap(
            "ALWAYSROTATE".to_string(),
            ui_font(12.5, modern),
            theme.text_main,
        );
        let text_clip = Rect::from_min_max(
            Pos2::new(logo_rect.right() + 8.0, title_rect.top()),
            Pos2::new(drag_right - 6.0, title_rect.bottom()),
        );
        ui.painter().with_clip_rect(text_clip).galley(
            Pos2::new(
                logo_rect.right() + 8.0,
                title_rect.center().y - title_galley.size().y * 0.5,
            ),
            title_galley,
            theme.text_main,
        );

        // Botones de ventana [−] [□] [×] a la derecha de la barra de título
        let caption_area = Rect::from_min_max(
            Pos2::new(drag_right, title_rect.top() + 2.0),
            Pos2::new(title_rect.right() - NORMAL_FRAME_PAD, title_rect.bottom() - 2.0),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(caption_area), |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;

                if Self::caption_icon_btn(ui, Icon::Close, true, "Cerrar", &theme, modern).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                let is_max = is_window_maximized(self.my_hwnd);
                if Self::caption_icon_btn(
                    ui,
                    if is_max {
                        Icon::Restore
                    } else {
                        Icon::Maximize
                    },
                    false,
                    if is_max { "Restaurar" } else { "Maximizar" },
                    &theme,
                    modern,
                )
                .clicked()
                {
                    toggle_maximize_window(self.my_hwnd);
                }
                if Self::caption_icon_btn(ui, Icon::Minimize, false, "Minimizar", &theme, modern).clicked()
                {
                    minimize_window(self.my_hwnd);
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
            });
        });

        // ── FILA 2: Selector de ventana + TODOS los controles integrados (sin flotar) ──
        let win_w = ctx.screen_rect().width();
        let wide_toolbar = win_w >= TOOLBAR_WIDE_THRESHOLD;

        egui::Frame::none()
            .fill(theme.bg_panel)
            .inner_margin(Margin {
                left: NORMAL_FRAME_PAD,
                right: NORMAL_FRAME_PAD,
                top: 6.0,
                bottom: 6.0,
            })
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;

                if wide_toolbar {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;

                        // Espacio reservado para los 11 botones + ángulo 44px + 4 separadores
                        let controls_w = 487.0;
                        let combo_w = (ui.available_width() - controls_w - 6.0).max(150.0);
                        dropdown_anchor = self.render_window_selector(ui, ctx, combo_w, 34.0, &theme);

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            // Nota: en right_to_left dibujamos desde el borde derecho en sub-bloque left_to_right
                            ui.allocate_ui_with_layout(
                                Vec2::new(controls_w, 34.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 3.0;
                                    self.render_bubble_group_a(ui, ctx, &theme, Vec2::splat(34.0), 16.0, 44.0, 11.5, modern);
                                    Self::vsep(ui, &theme, 22.0);
                                    self.render_bubble_group_b(ui, ctx, &theme, false, Vec2::splat(34.0), 16.0, modern);
                                    Self::vsep(ui, &theme, 22.0);
                                    if Self::icon_btn(
                                        ui,
                                        Icon::Refresh,
                                        Vec2::splat(34.0),
                                        16.0,
                                        false,
                                        false,
                                        "Actualizar lista de ventanas",
                                        &theme,
                                        modern,
                                    )
                                    .clicked()
                                    {
                                        self.refresh_windows_list(ctx);
                                    }
                                    if Self::icon_btn(
                                        ui,
                                        Icon::Settings,
                                        Vec2::splat(34.0),
                                        17.0,
                                        self.show_settings,
                                        false,
                                        "Ajustes",
                                        &theme,
                                        modern,
                                    )
                                    .clicked()
                                    {
                                        self.show_settings = !self.show_settings;
                                        self.show_window_dropdown = false;
                                    }
                                },
                            );
                        });
                    });
                } else {
                    // Ventana estrecha: selector arriba + barra de controles integrada debajo (sin flotar)
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let right_w = 80.0;
                            let combo_w = (ui.available_width() - right_w).max(120.0);
                            dropdown_anchor =
                                self.render_window_selector(ui, ctx, combo_w, 34.0, &theme);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                if Self::icon_btn(
                                    ui,
                                    Icon::Settings,
                                    Vec2::splat(34.0),
                                    17.0,
                                    self.show_settings,
                                    false,
                                    "Ajustes",
                                    &theme,
                                    modern,
                                )
                                .clicked()
                                {
                                    self.show_settings = !self.show_settings;
                                    self.show_window_dropdown = false;
                                }
                                if Self::icon_btn(
                                    ui,
                                    Icon::Refresh,
                                    Vec2::splat(34.0),
                                    16.0,
                                    false,
                                    false,
                                    "Actualizar lista de ventanas",
                                    &theme,
                                    modern,
                                )
                                .clicked()
                                {
                                    self.refresh_windows_list(ctx);
                                }
                            });
                        });
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            self.render_bubble_group_a(ui, ctx, &theme, Vec2::splat(34.0), 16.0, 44.0, 11.5, modern);
                            Self::vsep(ui, &theme, 22.0);
                            self.render_bubble_group_b(ui, ctx, &theme, false, Vec2::splat(34.0), 16.0, modern);
                        });
                    });
                }
            });

        // Popup desplegable con scroll visible y ajustado EXACTAMENTE al ancho del selector
        if self.show_window_dropdown && dropdown_anchor != Rect::NOTHING {
            let popup_pos = Pos2::new(dropdown_anchor.left(), dropdown_anchor.bottom() + 2.0);
            let popup_w = dropdown_anchor.width().max(240.0);
            let inner_w = (popup_w - 10.0).max(220.0);

            let area_resp = egui::Area::new(egui::Id::new("window_dropdown_popup"))
                .order(egui::Order::Foreground)
                .fixed_pos(popup_pos)
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(theme.bg_panel)
                        .rounding(Rounding::same(if modern { 12.0 } else { 1.0 }))
                        .stroke(Stroke::new(if modern { 1.5_f32 } else { 2.0_f32 }, theme.border_hi))
                        .inner_margin(Margin::same(5.0))
                        .show(ui, |ui| {
                            ui.set_min_width(inner_w);
                            ui.set_max_width(inner_w);

                            ui.add_sized(
                                Vec2::new(inner_w, 28.0),
                                egui::TextEdit::singleline(&mut self.dropdown_search)
                                    .hint_text("Filtrar ventanas...")
                                    .font(ui_font(12.0, modern))
                                    .margin(Margin::symmetric(8.0, 5.0)),
                            );

                            ui.add_space(4.0);
                            let sep_y = ui.cursor().top();
                            ui.painter().line_segment(
                                [
                                    Pos2::new(ui.min_rect().left(), sep_y),
                                    Pos2::new(ui.min_rect().left() + inner_w, sep_y),
                                ],
                                Stroke::new(1.0_f32, theme.border),
                            );
                            ui.add_space(4.0);

                            let query = self.dropdown_search.trim().to_lowercase();
                            let filtered: Vec<WindowItem> = self
                                .windows_list
                                .iter()
                                .filter(|w| {
                                    query.is_empty()
                                        || w.title.to_lowercase().contains(&query)
                                        || w.process_name.to_lowercase().contains(&query)
                                })
                                .cloned()
                                .collect();

                            let row_w = (inner_w - 16.0).max(180.0);
                            egui::ScrollArea::vertical()
                                .id_salt("dropdown_scroll")
                                .max_height(310.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.set_min_width(row_w);
                                    ui.set_max_width(row_w);
                                    ui.spacing_mut().item_spacing.y = 3.0;

                                    if filtered.is_empty() {
                                        ui.add_space(8.0);
                                        ui.label(
                                            RichText::new("Sin coincidencias")
                                                .monospace()
                                                .size(12.0)
                                                .color(theme.text_dim),
                                        );
                                        ui.add_space(8.0);
                                    } else {
                                        for item in filtered {
                                            let is_sel = item.handle == self.target_hwnd;
                                            let (row_rect, row_resp) = ui.allocate_exact_size(
                                                Vec2::new(row_w, 34.0),
                                                Sense::click(),
                                            );
                                            let hov = row_resp.hovered();
                                            let row_bg = if is_sel {
                                                theme.accent
                                            } else if hov {
                                                theme.bg_hover
                                            } else {
                                                theme.bg_surface
                                            };
                                            let row_fg = if is_sel {
                                                theme.accent_fg
                                            } else {
                                                theme.text_main
                                            };
                                            let badge_fg = if is_sel {
                                                theme.accent_fg
                                            } else {
                                                theme.text_dim
                                            };

                                            let painter = ui.painter();
                                            let r_round = Rounding::same(if modern { 7.0 } else { 0.0 });
                                            painter.rect_filled(row_rect, r_round, row_bg);
                                            if hov && !is_sel {
                                                painter.rect_stroke(
                                                    row_rect,
                                                    r_round,
                                                    Stroke::new(1.0_f32, theme.border_hi),
                                                );
                                            }

                                            let mut x = row_rect.left() + 6.0;
                                            if is_sel || hov {
                                                let arrow_r = Rect::from_min_size(
                                                    Pos2::new(x, row_rect.center().y - 6.0),
                                                    Vec2::splat(12.0),
                                                );
                                                icons::draw(
                                                    painter,
                                                    arrow_r,
                                                    Icon::ChevronRight,
                                                    10.0,
                                                    row_fg,
                                                );
                                            }
                                            x += 15.0;

                                            let ico_r = Rect::from_min_size(
                                                Pos2::new(x, row_rect.center().y - 10.0),
                                                Vec2::splat(20.0),
                                            );
                                            if let Some(tex) = self.window_icons.get(&item.handle) {
                                                painter.image(
                                                    tex.id(),
                                                    ico_r,
                                                    Rect::from_min_max(
                                                        Pos2::ZERO,
                                                        Pos2::new(1.0, 1.0),
                                                    ),
                                                    Color32::WHITE,
                                                );
                                            } else {
                                                icons::draw(
                                                    painter,
                                                    ico_r,
                                                    Icon::WindowFallback,
                                                    16.0,
                                                    badge_fg,
                                                );
                                            }
                                            x += 28.0;

                                            let show_badge = row_w >= 300.0;
                                            let badge_reserve = if show_badge {
                                                let b_txt = {
                                                    let b = item.display_badge();
                                                    if b.chars().count() > 10 {
                                                        let short: String = b
                                                            .chars()
                                                            .take(8)
                                                            .collect::<String>()
                                                            .trim_end_matches(|c: char| {
                                                                c == '-' || c == '_' || c == ' '
                                                            })
                                                            .to_string();
                                                        format!("{short}..")
                                                    } else {
                                                        b
                                                    }
                                                };
                                                let bg = painter.layout_no_wrap(
                                                    b_txt,
                                                    ui_font(10.0, modern),
                                                    badge_fg,
                                                );
                                                let bw = bg.size().x + 10.0;
                                                let b_rect = Rect::from_min_size(
                                                    Pos2::new(
                                                        row_rect.right() - bw - 6.0,
                                                        row_rect.center().y - 9.0,
                                                    ),
                                                    Vec2::new(bw, 18.0),
                                                );
                                                painter.rect_stroke(
                                                    b_rect,
                                                    Rounding::same(if modern { 5.0 } else { 0.0 }),
                                                    Stroke::new(
                                                        1.0_f32,
                                                        if is_sel {
                                                            theme.accent_fg
                                                        } else {
                                                            theme.border
                                                        },
                                                    ),
                                                );
                                                painter.galley(
                                                    Pos2::new(
                                                        b_rect.center().x - bg.size().x * 0.5,
                                                        b_rect.center().y - bg.size().y * 0.5,
                                                    ),
                                                    bg,
                                                    badge_fg,
                                                );
                                                bw + 12.0
                                            } else {
                                                8.0
                                            };

                                            let title_clip = Rect::from_min_max(
                                                Pos2::new(x, row_rect.top()),
                                                Pos2::new(
                                                    (row_rect.right() - badge_reserve)
                                                        .max(x + 10.0),
                                                    row_rect.bottom(),
                                                ),
                                            );
                                            let tg = painter.layout_no_wrap(
                                                item.display_title(),
                                                ui_font(12.0, modern),
                                                row_fg,
                                            );
                                            painter.with_clip_rect(title_clip).galley(
                                                Pos2::new(
                                                    x,
                                                    row_rect.center().y - tg.size().y * 0.5,
                                                ),
                                                tg,
                                                row_fg,
                                            );

                                            if row_resp
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .on_hover_text(format!(
                                                    "{} [{}]",
                                                    item.display_title(),
                                                    item.display_badge()
                                                ))
                                                .clicked()
                                            {
                                                self.set_target(item.handle, Some(item.title));
                                                self.show_window_dropdown = false;
                                            }
                                        }
                                    }
                                });
                        });
                });

            if ctx.input(|i| i.pointer.primary_clicked()) {
                let click_pos = ctx
                    .input(|i| i.pointer.interact_pos())
                    .unwrap_or_default();
                if !area_resp.response.rect.contains(click_pos)
                    && !dropdown_anchor.contains(click_pos)
                {
                    self.show_window_dropdown = false;
                }
            }
        }
    }

    fn render_window_selector(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        combo_w: f32,
        combo_h: f32,
        theme: &ThemeDefinition,
    ) -> Rect {
        let modern = self.config.ui_style == UiStyle::Modern;
        let (combo_rect, combo_resp) =
            ui.allocate_exact_size(Vec2::new(combo_w, combo_h), Sense::click());

        let hov = combo_resp.hovered();
        let painter = ui.painter();
        painter.rect(
            combo_rect,
            Rounding::same(if modern { 9.0 } else { 1.0 }),
            if hov { theme.bg_hover } else { theme.bg_surface },
            Stroke::new(
                1.0_f32,
                if self.show_window_dropdown || hov {
                    theme.border_hi
                } else {
                    theme.border
                },
            ),
        );

        let ico_rect = Rect::from_min_size(
            Pos2::new(combo_rect.left() + 8.0, combo_rect.center().y - 10.0),
            Vec2::splat(20.0),
        );
        if let Some(tex) = self.window_icons.get(&self.target_hwnd) {
            painter.image(
                tex.id(),
                ico_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            icons::draw(painter, ico_rect, Icon::WindowFallback, 16.0, theme.text_dim);
        }

        let selected_label = if self.target_title.is_empty() {
            "Seleccionar ventana...".to_string()
        } else {
            self.target_title.clone()
        };
        let clip = Rect::from_min_max(
            Pos2::new(combo_rect.left() + 34.0, combo_rect.top()),
            Pos2::new(combo_rect.right() - 26.0, combo_rect.bottom()),
        );
        let galley = painter.layout_no_wrap(
            selected_label,
            ui_font(12.0, modern),
            theme.text_main,
        );
        painter.with_clip_rect(clip).galley(
            Pos2::new(clip.left(), combo_rect.center().y - galley.size().y * 0.5),
            galley,
            theme.text_main,
        );

        let chev_rect = Rect::from_min_size(
            Pos2::new(combo_rect.right() - 22.0, combo_rect.top()),
            Vec2::new(18.0, combo_rect.height()),
        );
        icons::draw(painter, chev_rect, Icon::ChevronDown, 12.0, theme.text_dim);

        if combo_resp
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Seleccionar ventana (con scroll)")
            .clicked()
        {
            self.show_window_dropdown = !self.show_window_dropdown;
            if self.show_window_dropdown {
                self.refresh_windows_list(ctx);
                self.dropdown_search.clear();
            }
        }
        combo_rect
    }

    fn compute_image_placement(available: Rect, tex_size: Vec2, fill_crop: bool) -> (Rect, Rect) {
        if tex_size.x <= 0.0
            || tex_size.y <= 0.0
            || available.width() <= 0.0
            || available.height() <= 0.0
        {
            return (available, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
        }
        let img_aspect = tex_size.x / tex_size.y;
        let box_aspect = available.width() / available.height();

        if !fill_crop {
            let scale = (available.width() / tex_size.x).min(available.height() / tex_size.y);
            let draw_size = tex_size * scale;
            (
                Rect::from_center_size(available.center(), draw_size),
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            )
        } else {
            let uv = if img_aspect > box_aspect {
                let visible_u = (box_aspect / img_aspect).clamp(0.01, 1.0);
                let margin = (1.0 - visible_u) * 0.5;
                Rect::from_min_max(Pos2::new(margin, 0.0), Pos2::new(1.0 - margin, 1.0))
            } else {
                let visible_v = (img_aspect / box_aspect).clamp(0.01, 1.0);
                let margin = (1.0 - visible_v) * 0.5;
                Rect::from_min_max(Pos2::new(0.0, margin), Pos2::new(1.0, 1.0 - margin))
            };
            (available, uv)
        }
    }

    fn render_viewport(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        over_resize_border: bool,
    ) {
        let theme = get_theme(&self.config.theme).clone();
        let outer = ui.available_rect_before_wrap();

        // En Normal dejamos un margen/bisel retro visible de 10 px alrededor de la preview
        // (fondo de marco, agarrable para mover la ventana como un marco clásico).
        let (available, has_bezel) = if self.view_state == ViewState::Normal {
            let inner = Rect::from_min_max(
                Pos2::new(outer.left() + NORMAL_FRAME_PAD, outer.top()),
                Pos2::new(
                    (outer.right() - NORMAL_FRAME_PAD).max(outer.left() + NORMAL_FRAME_PAD + 10.0),
                    (outer.bottom() - NORMAL_FRAME_PAD).max(outer.top() + 10.0),
                ),
            );
            (inner, true)
        } else {
            (outer, false)
        };

        // Pintar el marco/bisel en modo Normal
        if has_bezel {
            ui.painter().rect_filled(outer, Rounding::ZERO, theme.bg_panel);
            ui.painter()
                .rect_stroke(available, Rounding::ZERO, Stroke::new(1.0_f32, theme.border));
        }

        // En modo Ventana (Zen): zona superior interior de arrastre (excluyendo bordes de resize)
        if self.view_state == ViewState::WindowZen
            && !over_resize_border
            && !self.bubble_hovered
            && self.bubble_drag_origin.is_none()
        {
            let drag_left = available.left() + RESIZE_BORDER + 2.0;
            let drag_right = (available.right() - RESIZE_BORDER - 2.0).max(drag_left);
            let drag_top = available.top() + RESIZE_BORDER + 1.0;
            let drag_zone = Rect::from_min_max(
                Pos2::new(drag_left, drag_top),
                Pos2::new(drag_right, drag_top + 26.0),
            );
            if drag_zone.width() > 20.0 {
                let drag_resp = ui.interact(
                    drag_zone,
                    ui.id().with("zen_drag_zone"),
                    Sense::click_and_drag(),
                );
                if drag_resp.hovered() {
                    ctx.set_cursor_icon(CursorIcon::Grab);
                }
                if drag_resp.double_clicked() {
                    self.auto_fit_window_to_target();
                } else if drag_resp.is_pointer_button_down_on() {
                    self.begin_window_drag();
                }
            }
        }

        if let Some(tex) = &self.frame_texture {
            let (draw_rect, uv) =
                Self::compute_image_placement(available, tex.size_vec2(), self.is_fill_mode);
            self.last_image_rect = draw_rect;
            self.last_image_uv = uv;

            ui.painter().rect_filled(available, 0.0, theme.bg_void);
            ui.painter()
                .with_clip_rect(available)
                .image(tex.id(), draw_rect, uv, Color32::WHITE);

            if !over_resize_border
                && !self.bubble_hovered
                && self.bubble_drag_origin.is_none()
                && !self.show_window_dropdown
                && !self.show_settings
            {
                let inner_rect = if self.view_state == ViewState::Fullscreen {
                    available
                } else {
                    Rect::from_min_max(
                        Pos2::new(
                            available.left() + if has_bezel { 0.0 } else { RESIZE_BORDER },
                            available.top() + if has_bezel { 0.0 } else { RESIZE_BORDER },
                        ),
                        Pos2::new(
                            (available.right() - if has_bezel { 0.0 } else { RESIZE_BORDER })
                                .max(available.left() + 10.0),
                            (available.bottom() - if has_bezel { 0.0 } else { RESIZE_BORDER })
                                .max(available.top() + 10.0),
                        ),
                    )
                };
                let resp = ui.interact(
                    inner_rect,
                    ui.id().with("viewport_inter"),
                    Sense::click_and_drag(),
                );

                if resp.double_clicked() {
                    self.pending_click_pos = None;
                    let alt = ctx.input(|i| i.modifiers.alt);
                    if self.is_interactive && !alt && self.target_hwnd != 0 {
                        if let Some(pos) = resp
                            .interact_pointer_pos()
                            .or_else(|| ctx.input(|i| i.pointer.hover_pos()))
                        {
                            self.send_double_click_to_target(pos);
                        }
                    } else {
                        self.auto_fit_window_to_target();
                    }
                } else if resp.drag_started() {
                    let alt = ctx.input(|i| i.modifiers.alt);
                    if self.view_state != ViewState::Fullscreen
                        && (alt || !self.is_interactive || self.target_hwnd == 0)
                    {
                        self.pending_click_pos = None;
                        self.begin_window_drag();
                    } else if let Some(pos) = resp.interact_pointer_pos() {
                        self.pending_click_pos = Some(pos);
                    }
                } else if resp.dragged() {
                    if self.view_state != ViewState::Fullscreen {
                        if let (Some(start), Some(cur)) =
                            (self.pending_click_pos, ctx.input(|i| i.pointer.hover_pos()))
                        {
                            if start.distance(cur) > 5.0 {
                                self.pending_click_pos = None;
                                self.begin_window_drag();
                            }
                        }
                    }
                } else if resp.drag_stopped() {
                    if let Some(start) = self.pending_click_pos.take() {
                        self.send_click_to_target(start, false);
                    }
                } else if resp.clicked() {
                    self.pending_click_pos = None;
                    let alt = ctx.input(|i| i.modifiers.alt);
                    if self.is_interactive && !alt {
                        if let Some(pos) = resp.interact_pointer_pos() {
                            self.send_click_to_target(pos, false);
                        }
                    }
                } else if resp.secondary_clicked() {
                    if self.is_interactive {
                        if let Some(pos) = resp.interact_pointer_pos() {
                            self.send_click_to_target(pos, true);
                        }
                    }
                }

                let scroll_y = ctx.input(|i| i.smooth_scroll_delta.y);
                if scroll_y.abs() > 0.5
                    && resp.hovered()
                    && self.is_interactive
                    && !IS_SIMULATING_INPUT.load(Ordering::Relaxed)
                {
                    if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
                        if let Some((tx, ty)) = self.calculate_target_coordinates(pos) {
                            if let Some((l, t, _, _)) = get_window_rect(self.target_hwnd) {
                                forward_mouse_wheel(
                                    self.my_hwnd,
                                    self.target_hwnd,
                                    l + tx,
                                    t + ty,
                                    (scroll_y * 2.0) as i32,
                                    self.is_ghost_enabled,
                                    self.is_always_on_top,
                                );
                            }
                        }
                    }
                }
            }
        } else {
            self.last_image_rect = Rect::NOTHING;
            ui.painter().rect_filled(available, 0.0, theme.bg_void);

            if !over_resize_border
                && !self.bubble_hovered
                && self.bubble_drag_origin.is_none()
                && !self.show_window_dropdown
                && !self.show_settings
            {
                let bg_resp = ui.interact(available, ui.id().with("empty_bg_drag"), Sense::drag());
                if bg_resp.is_pointer_button_down_on() {
                    self.begin_window_drag();
                }
            }

            let modern = self.config.ui_style == UiStyle::Modern;
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(available), |ui| {
                ui.vertical_centered(|ui| {
                    let top_pad = ((available.height() - 190.0) * 0.42).max(20.0);
                    ui.add_space(top_pad);

                    let (box_r, _) = ui.allocate_exact_size(Vec2::splat(72.0), Sense::hover());
                    ui.painter().rect(
                        box_r,
                        Rounding::same(if modern { 16.0 } else { 1.0 }),
                        theme.bg_panel,
                        Stroke::new(if modern { 1.4_f32 } else { 1.0_f32 }, theme.border_hi),
                    );
                    if let Some(logo) = &self.logo_texture {
                        ui.painter().image(
                            logo.id(),
                            box_r.shrink(10.0),
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    ui.add_space(14.0);
                    let heading = if modern {
                        "AlwaysRotate"
                    } else {
                        "[ ALWAYSROTATE ]"
                    };
                    ui.label(
                        ui_text(heading, if modern { 19.0 } else { 17.0 }, modern)
                            .strong()
                            .color(theme.text_main),
                    );
                    ui.add_space(6.0);
                    let sub_msg = self.status_message.as_str();
                    ui.label(ui_text(sub_msg, 12.5, modern).color(theme.text_dim));
                    ui.add_space(12.0);
                    let hint_text = if modern {
                        "Ctrl + Alt + R  ·  Capturar ventana activa"
                    } else {
                        "CTRL+ALT+R  CAPTURAR VENTANA ACTIVA"
                    };
                    let hg = ui.painter().layout_no_wrap(
                        hint_text.to_string(),
                        ui_font(11.5, modern),
                        if modern { theme.border_hi } else { theme.text_main },
                    );
                    let box_size = Vec2::new(hg.size().x + 26.0, hg.size().y + 12.0);
                    let (hr, _) = ui.allocate_exact_size(box_size, Sense::hover());
                    ui.painter().rect(
                        hr,
                        Rounding::same(if modern { 14.0 } else { 1.0 }),
                        theme.bg_panel,
                        Stroke::new(1.0_f32, if modern { theme.border } else { theme.border_hi }),
                    );
                    ui.painter().galley(
                        Pos2::new(
                            hr.center().x - hg.size().x * 0.5,
                            hr.center().y - hg.size().y * 0.5,
                        ),
                        hg,
                        if modern { theme.border_hi } else { theme.text_main },
                    );
                });
            });
        }

        // Permitir mover la ventana agarrando la franja interior del bisel en Normal
        if has_bezel && !over_resize_border && !self.bubble_hovered && self.bubble_drag_origin.is_none() {
            let bezel_zones = [
                Rect::from_min_max(
                    Pos2::new(outer.left() + RESIZE_BORDER, available.bottom()),
                    Pos2::new(outer.right() - RESIZE_BORDER, outer.bottom() - RESIZE_BORDER),
                ),
                Rect::from_min_max(
                    Pos2::new(outer.left() + RESIZE_BORDER, outer.top()),
                    Pos2::new(available.left(), outer.bottom() - RESIZE_BORDER),
                ),
                Rect::from_min_max(
                    Pos2::new(available.right(), outer.top()),
                    Pos2::new(outer.right() - RESIZE_BORDER, outer.bottom() - RESIZE_BORDER),
                ),
            ];
            for (i, z) in bezel_zones.iter().enumerate() {
                if z.width() > 2.0 && z.height() > 2.0 {
                    let zr = ui.interact(*z, ui.id().with(("bezel_drag", i)), Sense::drag());
                    if zr.hovered() {
                        ctx.set_cursor_icon(CursorIcon::Grab);
                    }
                    if zr.is_pointer_button_down_on() {
                        self.begin_window_drag();
                    }
                }
            }
        }
    }

    fn send_click_to_target(&mut self, pos: Pos2, is_right: bool) {
        if !self.is_interactive {
            return;
        }
        if let Some((tx, ty)) = self.calculate_target_coordinates(pos) {
            if is_window_visible(self.target_hwnd) {
                if !is_right && is_iconic(self.target_hwnd) {
                    restore_window(self.target_hwnd);
                }
                if let Some((l, t, _, _)) = get_window_rect(self.target_hwnd) {
                    let mut sx = l + tx;
                    let mut sy = t + ty;
                    if !is_right {
                        let dbl_ms = get_double_click_time_ms().saturating_sub(40) as u128;
                        let matched_prev = self.last_left_click.and_then(|(ts, lpos, lx, ly)| {
                            if ts.elapsed().as_millis() <= dbl_ms
                                && (pos.distance(lpos) <= 6.0
                                    || ((sx - lx).abs() <= 6 && (sy - ly).abs() <= 6))
                            {
                                Some((lx, ly))
                            } else {
                                None
                            }
                        });
                        if let Some((lx, ly)) = matched_prev {
                            // 2.º clic cercano (p. ej. si egui lo trató como drag_stopped): anclar al mismo píxel
                            sx = lx;
                            sy = ly;
                            self.last_left_click = None;
                        } else {
                            self.last_left_click = Some((Instant::now(), pos, sx, sy));
                        }
                    }
                    forward_mouse_click(
                        self.my_hwnd,
                        self.target_hwnd,
                        sx,
                        sy,
                        is_right,
                        false,
                        self.is_ghost_enabled,
                        self.is_always_on_top,
                    );
                }
            }
        }
    }

    fn send_double_click_to_target(&mut self, pos: Pos2) {
        if !self.is_interactive {
            return;
        }
        if let Some((tx, ty)) = self.calculate_target_coordinates(pos) {
            if is_window_visible(self.target_hwnd) {
                if is_iconic(self.target_hwnd) {
                    restore_window(self.target_hwnd);
                }
                if let Some((l, t, _, _)) = get_window_rect(self.target_hwnd) {
                    let sx = l + tx;
                    let sy = t + ty;
                    let dbl_ms = get_double_click_time_ms().saturating_sub(40) as u128;
                    let prev = self.last_left_click.take();
                    let (target_pt, send_double_pair) = if let Some((ts, lpos, lx, ly)) = prev {
                        if ts.elapsed().as_millis() <= dbl_ms {
                            if pos.distance(lpos) <= 6.0
                                || ((sx - lx).abs() <= 6 && (sy - ly).abs() <= 6)
                            {
                                // El 1.er clic ya se envió hace un instante: enviamos el 2.º en el mismo píxel exacto
                                ((lx, ly), false)
                            } else {
                                // egui no valida distancia para double_clicked: fueron 2 clics distintos
                                self.last_left_click = Some((Instant::now(), pos, sx, sy));
                                ((sx, sy), false)
                            }
                        } else {
                            ((sx, sy), true)
                        }
                    } else {
                        ((sx, sy), true)
                    };

                    forward_mouse_click(
                        self.my_hwnd,
                        self.target_hwnd,
                        target_pt.0,
                        target_pt.1,
                        false,
                        send_double_pair,
                        self.is_ghost_enabled,
                        self.is_always_on_top,
                    );
                }
            }
        }
    }

    /// Burbuja / barra flotante retro (solo en Ventana/Zen y Pantalla Completa):
    /// En modo Normal los controles van integrados en la barra superior para no tapar nunca el vídeo.
    fn render_floating_bubble(&mut self, ctx: &egui::Context) {
        if self.view_state == ViewState::Normal {
            self.bubble_hovered = false;
            self.bubble_drag_origin = None;
            return;
        }
        let theme = get_theme(&self.config.theme).clone();
        let modern = self.config.ui_style == UiStyle::Modern;
        let is_zen_or_fs = true;
        let sr = ctx.screen_rect();

        // Posición local del ratón (en Zen/Fullscreen usamos GetCursorPos en vivo para evitar posiciones obsoletas sin foco)
        let ptr_local: Option<Pos2> = if is_zen_or_fs && self.my_hwnd != 0 {
            if let (Some((cx, cy)), Some((wl, wt, wr, wb))) =
                (get_cursor_pos(), get_window_rect(self.my_hwnd))
            {
                if cx >= wl && cx <= wr && cy >= wt && cy <= wb {
                    let ppp = ctx.pixels_per_point().max(1.0);
                    Some(Pos2::new(
                        (cx - wl) as f32 / ppp,
                        (cy - wt) as f32 / ppp,
                    ))
                } else {
                    None
                }
            } else {
                ctx.input(|i| i.pointer.hover_pos())
            }
        } else {
            ctx.input(|i| i.pointer.hover_pos())
        };

        // Actualizar arrastre de la burbuja si está activo (no se suelta aunque se mueva rápido)
        if let Some((ptr0, pos0)) = self.bubble_drag_origin {
            if is_left_mouse_down() {
                if let Some(cur) = ptr_local {
                    let next = pos0 + (cur - ptr0);
                    let bw = self.bubble_last_rect.width().max(60.0);
                    let bh = self.bubble_last_rect.height().max(44.0);
                    let top_min = sr.top() + 8.0;
                    let clamped = Pos2::new(
                        next.x.clamp(sr.left() + 8.0, (sr.right() - bw - 8.0).max(sr.left() + 8.0)),
                        next.y.clamp(top_min, (sr.bottom() - bh - 8.0).max(top_min)),
                    );
                    self.bubble_pos = Some(clamped);
                    ctx.request_repaint();
                }
            } else {
                self.bubble_drag_origin = None;
            }
        }

        // Auto-ocultado en modo Ventana (Zen) y Pantalla Completa
        if is_zen_or_fs {
            let trigger_w = (sr.width() * 0.45).clamp(150.0, 240.0);
            let trigger_h = (sr.height() * 0.16).clamp(58.0, 84.0);
            let reveal_zone = Rect::from_min_max(
                Pos2::new((sr.right() - trigger_w).max(sr.left()), sr.top()),
                Pos2::new(sr.right(), (sr.top() + trigger_h).min(sr.bottom())),
            );
            let hover_dragged_bubble = self.bubble_pos.is_some()
                && self.bubble_last_rect != Rect::NOTHING
                && ptr_local.map_or(false, |p| self.bubble_last_rect.expand(8.0).contains(p));
            let hover_open_bubble = self.zen_menu_visible
                && self.bubble_last_rect != Rect::NOTHING
                && ptr_local.map_or(false, |p| self.bubble_last_rect.expand(12.0).contains(p));
            let hover_corner = ptr_local.map_or(false, |p| reveal_zone.contains(p));

            if self.show_settings
                || self.bubble_drag_origin.is_some()
                || hover_corner
                || hover_open_bubble
                || hover_dragged_bubble
            {
                self.zen_menu_visible = true;
                self.zen_menu_last_seen = Instant::now();
            } else if self.zen_menu_visible
                && self.zen_menu_last_seen.elapsed() >= Duration::from_millis(ZEN_HIDE_GRACE_MS)
            {
                self.zen_menu_visible = false;
                self.bubble_hovered = false;
            }

            if !self.zen_menu_visible {
                self.bubble_hovered = false;
                // Sutil indicador en la esquina superior derecha para saber dónde acercar el ratón
                let tab_painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::new("zen_reveal_tab"),
                ));
                let tab_rect = Rect::from_min_size(
                    Pos2::new(sr.right() - 46.0, sr.top() + 8.0),
                    Vec2::new(34.0, 5.0),
                );
                let tab_bg = Color32::from_rgba_unmultiplied(
                    theme.bg_panel.r(),
                    theme.bg_panel.g(),
                    theme.bg_panel.b(),
                    175,
                );
                let tab_fg = Color32::from_rgba_unmultiplied(
                    theme.border_hi.r(),
                    theme.border_hi.g(),
                    theme.border_hi.b(),
                    195,
                );
                tab_painter.rect(
                    tab_rect,
                    Rounding::same(if modern { 3.0 } else { 1.0 }),
                    tab_bg,
                    Stroke::new(1.0_f32, tab_fg),
                );
                return;
            }
        }

        let panel_bg = Color32::from_rgba_unmultiplied(
            theme.bg_panel.r(),
            theme.bg_panel.g(),
            theme.bg_panel.b(),
            if modern { 244 } else { 242 },
        );
        let border_col = theme.border_hi;

        let status_tip = if self.target_hwnd != 0 {
            format!(
                "Controles  |  {}°  |  {}x{}  |  {} FPS",
                self.current_angle,
                self.last_target_width,
                self.last_target_height,
                self.config.target_fps
            )
        } else {
            format!(
                "Controles  |  {}°  |  {} FPS",
                self.current_angle, self.config.target_fps
            )
        };

        let narrow_bubble = sr.width() < 620.0;

        let mut area = egui::Area::new(egui::Id::new("floating_bubble"))
            .order(egui::Order::Foreground);

        if let Some(pos) = self.bubble_pos {
            let bw = self.bubble_last_rect.width().max(48.0);
            let bh = self.bubble_last_rect.height().max(44.0);
            let top_min = sr.top() + 8.0;
            let safe = Pos2::new(
                pos.x.clamp(sr.left() + 8.0, (sr.right() - bw - 8.0).max(sr.left() + 8.0)),
                pos.y.clamp(top_min, (sr.bottom() - bh - 8.0).max(top_min)),
            );
            self.bubble_pos = Some(safe);
            area = area.fixed_pos(safe);
        } else {
            let anchor = if is_zen_or_fs {
                Align2::RIGHT_TOP
            } else {
                Align2::RIGHT_BOTTOM
            };
            let offset = if is_zen_or_fs {
                Vec2::new(-14.0, 14.0)
            } else {
                Vec2::new(-18.0, -18.0)
            };
            area = area.anchor(anchor, offset);
        }

        let area_resp = area.show(ctx, |ui| {
            let pill_round = if modern {
                if self.bubble_expanded && narrow_bubble {
                    Rounding::same(18.0)
                } else {
                    Rounding::same(26.0)
                }
            } else {
                Rounding::same(2.0)
            };
            egui::Frame::none()
                .fill(panel_bg)
                .rounding(pill_round)
                .stroke(Stroke::new(if modern { 1.5_f32 } else { 2.0_f32 }, border_col))
                .inner_margin(Margin::same(if modern { 6.0 } else { 5.0 }))
                .show(ui, |ui| {
                    if self.bubble_expanded && narrow_bubble {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                self.render_bubble_grip(ui, ctx, &theme, modern);
                                self.render_bubble_group_a(ui, ctx, &theme, Vec2::splat(36.0), 17.0, 50.0, 12.5, modern);
                                if Self::icon_btn(
                                    ui,
                                    Icon::BubbleMenu,
                                    Vec2::splat(34.0),
                                    16.0,
                                    true,
                                    false,
                                    &status_tip,
                                    &theme,
                                    modern,
                                )
                                .clicked()
                                {
                                    self.bubble_expanded = false;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                self.render_bubble_group_b(ui, ctx, &theme, is_zen_or_fs, Vec2::splat(36.0), 17.0, modern);
                            });
                        });
                    } else {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            self.render_bubble_grip(ui, ctx, &theme, modern);
                            if self.bubble_expanded {
                                self.render_bubble_group_a(ui, ctx, &theme, Vec2::splat(36.0), 17.0, 50.0, 12.5, modern);
                                Self::vsep(ui, &theme, 24.0);
                                self.render_bubble_group_b(ui, ctx, &theme, is_zen_or_fs, Vec2::splat(36.0), 17.0, modern);
                            }
                            if Self::icon_btn(
                                ui,
                                Icon::BubbleMenu,
                                Vec2::splat(36.0),
                                18.0,
                                self.bubble_expanded,
                                false,
                                &status_tip,
                                &theme,
                                modern,
                            )
                            .clicked()
                            {
                                self.bubble_expanded = !self.bubble_expanded;
                            }
                        });
                    }
                });
        });

        self.bubble_last_rect = area_resp.response.rect;
        self.bubble_hovered = area_resp.response.rect.expand(4.0).contains(
            ctx.input(|i| i.pointer.hover_pos())
                .unwrap_or(Pos2::new(-1000.0, -1000.0)),
        );
    }

    fn render_bubble_grip(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        theme: &ThemeDefinition,
        modern: bool,
    ) {
        let (grip_r, grip_resp) =
            ui.allocate_exact_size(Vec2::new(22.0, 36.0), Sense::click_and_drag());
        let hov = grip_resp.hovered() || self.bubble_drag_origin.is_some();
        let bg = if hov { theme.bg_hover } else { theme.bg_void };
        ui.painter().rect(
            grip_r,
            Rounding::same(if modern { 11.0 } else { 1.0 }),
            bg,
            Stroke::new(
                1.0_f32,
                if hov { theme.border_hi } else { theme.border },
            ),
        );
        icons::draw_styled(
            ui.painter(),
            grip_r,
            Icon::DragGrip,
            16.0,
            if hov { theme.text_main } else { theme.text_dim },
            bg,
            modern,
        );
        if grip_resp.hovered() {
            ctx.set_cursor_icon(CursorIcon::Grab);
        }
        if grip_resp.is_pointer_button_down_on() && self.bubble_drag_origin.is_none() {
            if let Some(cur) = ctx.input(|i| i.pointer.hover_pos()) {
                let start_pos = self.bubble_pos.unwrap_or(self.bubble_last_rect.left_top());
                self.bubble_drag_origin = Some((cur, start_pos));
                self.window_drag_origin = None;
            }
        }
        let _ = grip_resp.on_hover_text("Arrastrar barra de controles");
    }

    fn render_bubble_group_a(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        theme: &ThemeDefinition,
        btn_sz: Vec2,
        icon_sz: f32,
        angle_w: f32,
        angle_font: f32,
        modern: bool,
    ) {
        if Self::icon_btn(
            ui,
            Icon::RotateCCW,
            btn_sz,
            icon_sz,
            false,
            false,
            "Girar -90°",
            theme,
            modern,
        )
        .clicked()
        {
            self.apply_angle(self.current_angle - 90);
        }
        if Self::retro_btn(
            ui,
            &format!("{}°", self.current_angle),
            angle_font,
            true,
            theme,
            Vec2::new(angle_w, btn_sz.y),
            modern,
        )
        .on_hover_text("Rotar +90° (clic)")
        .clicked()
        {
            self.apply_angle(self.current_angle + 90);
        }
        if Self::icon_btn(
            ui,
            Icon::RotateCW,
            btn_sz,
            icon_sz,
            false,
            false,
            "Girar +90°",
            theme,
            modern,
        )
        .clicked()
        {
            self.apply_angle(self.current_angle + 90);
        }
        Self::vsep(ui, theme, (btn_sz.y - 12.0).max(16.0));
        if Self::icon_btn(
            ui,
            Icon::Pin,
            btn_sz,
            icon_sz,
            self.is_always_on_top,
            false,
            "Fijo encima",
            theme,
            modern,
        )
        .clicked()
        {
            self.toggle_pin(ctx);
        }
        if Self::icon_btn(
            ui,
            Icon::Interact,
            btn_sz,
            icon_sz,
            self.is_interactive,
            false,
            "Clics interactivos",
            theme,
            modern,
        )
        .clicked()
        {
            self.is_interactive = !self.is_interactive;
        }
        if Self::icon_btn(
            ui,
            Icon::Ghost,
            btn_sz,
            icon_sz + 1.0,
            self.is_ghost_enabled,
            false,
            "Ocultar ventana original",
            theme,
            modern,
        )
        .clicked()
        {
            self.toggle_ghost();
        }
    }

    fn render_bubble_group_b(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        theme: &ThemeDefinition,
        is_zen_or_fs: bool,
        btn_sz: Vec2,
        icon_sz: f32,
        modern: bool,
    ) {
        if Self::icon_btn(
            ui,
            Icon::Fit,
            btn_sz,
            icon_sz + 1.0,
            false,
            false,
            "Auto-ajustar al video",
            theme,
            modern,
        )
        .clicked()
        {
            self.auto_fit_window_to_target();
        }
        if Self::icon_btn(
            ui,
            Icon::Fill,
            btn_sz,
            icon_sz,
            self.is_fill_mode,
            false,
            if self.is_fill_mode {
                "Ajustar completo (proporcion)"
            } else {
                "Rellenar sin bandas (recorte)"
            },
            theme,
            modern,
        )
        .clicked()
        {
            self.is_fill_mode = !self.is_fill_mode;
        }
        Self::vsep(ui, theme, (btn_sz.y - 12.0).max(16.0));
        if Self::icon_btn(
            ui,
            Icon::ZenWindow,
            btn_sz,
            icon_sz + 1.0,
            self.view_state == ViewState::WindowZen,
            false,
            "Modo Ventana (F10)",
            theme,
            modern,
        )
        .clicked()
        {
            let next = if self.view_state == ViewState::WindowZen {
                ViewState::Normal
            } else {
                ViewState::WindowZen
            };
            self.set_view_state(next, ctx);
        }
        if Self::icon_btn(
            ui,
            if self.view_state == ViewState::Fullscreen {
                Icon::ExitFullscreen
            } else {
                Icon::Fullscreen
            },
            btn_sz,
            icon_sz,
            self.view_state == ViewState::Fullscreen,
            false,
            if self.view_state == ViewState::Fullscreen {
                "Salir pantalla completa (F11 / Esc)"
            } else {
                "Pantalla completa (F11)"
            },
            theme,
            modern,
        )
        .clicked()
        {
            let next = if self.view_state == ViewState::Fullscreen {
                self.prev_view_state
            } else {
                ViewState::Fullscreen
            };
            self.set_view_state(next, ctx);
        }
        if is_zen_or_fs {
            if Self::icon_btn(
                ui,
                Icon::Settings,
                btn_sz,
                icon_sz,
                self.show_settings,
                false,
                "Ajustes",
                theme,
                modern,
            )
            .clicked()
            {
                self.show_settings = !self.show_settings;
            }
            if Self::icon_btn(
                ui,
                Icon::Close,
                btn_sz,
                icon_sz - 2.0,
                false,
                true,
                "Volver a Normal (Esc)",
                theme,
                modern,
            )
            .clicked()
            {
                self.set_view_state(ViewState::Normal, ctx);
            }
        }
    }

    fn vsep(ui: &mut egui::Ui, theme: &ThemeDefinition, h: f32) {
        let (r, _) = ui.allocate_exact_size(Vec2::new(6.0, h), Sense::hover());
        ui.painter().line_segment(
            [
                Pos2::new(r.center().x, r.top()),
                Pos2::new(r.center().x, r.bottom()),
            ],
            Stroke::new(1.0_f32, theme.border),
        );
    }

    fn render_settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let theme = get_theme(&self.config.theme).clone();
        let modern = self.config.ui_style == UiStyle::Modern;
        let screen = ctx.screen_rect();

        egui::Area::new(egui::Id::new("settings_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.left_top())
            .show(ctx, |ui| {
                let (_, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    screen,
                    Rounding::ZERO,
                    Color32::from_rgba_unmultiplied(0, 0, 0, if modern { 165 } else { 150 }),
                );
                if resp.clicked() {
                    self.show_settings = false;
                    self.recording_action_id = None;
                }
            });

        let modal_w = (screen.width() - 32.0).min(520.0).max(220.0);
        let modal_h = (screen.height() - 40.0).min(580.0).max(220.0);

        egui::Area::new(egui::Id::new("settings_modal"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let outer_stroke = if modern {
                    Stroke::new(1.5_f32, theme.border_hi)
                } else {
                    Stroke::new(2.0_f32, theme.border_hi)
                };
                egui::Frame::none()
                    .fill(theme.bg_panel)
                    .rounding(Rounding::same(if modern { 14.0 } else { 0.0 }))
                    .stroke(outer_stroke)
                    .inner_margin(Margin::same(if modern { 0.0 } else { 3.0 }))
                    .show(ui, |ui| {
                        egui::Frame::none()
                            .fill(theme.bg_panel)
                            .rounding(Rounding::same(if modern { 14.0 } else { 0.0 }))
                            .stroke(if modern {
                                Stroke::NONE
                            } else {
                                Stroke::new(1.0_f32, theme.border)
                            })
                            .inner_margin(Margin::same(0.0))
                            .show(ui, |ui| {
                                ui.set_width(modal_w);
                                ui.set_height(modal_h);

                                // Barra de título
                                let header_rect = Rect::from_min_size(
                                    ui.cursor().min,
                                    Vec2::new(modal_w, 38.0),
                                );
                                ui.painter().rect_filled(
                                    header_rect,
                                    if modern {
                                        Rounding {
                                            nw: 14.0,
                                            ne: 14.0,
                                            sw: 0.0,
                                            se: 0.0,
                                        }
                                    } else {
                                        Rounding::ZERO
                                    },
                                    theme.bg_surface,
                                );
                                ui.painter().line_segment(
                                    [header_rect.left_bottom(), header_rect.right_bottom()],
                                    Stroke::new(1.0_f32, if modern { theme.border } else { theme.border_hi }),
                                );

                                ui.allocate_new_ui(
                                    egui::UiBuilder::new().max_rect(header_rect),
                                    |ui| {
                                        ui.horizontal_centered(|ui| {
                                            ui.add_space(12.0);
                                            ui.label(
                                                ui_text("AJUSTES", 14.0, modern)
                                                    .strong()
                                                    .color(theme.text_main),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.add_space(8.0);
                                                    if Self::icon_btn(
                                                        ui,
                                                        Icon::Close,
                                                        Vec2::splat(26.0),
                                                        12.5,
                                                        false,
                                                        true,
                                                        "Cerrar (Esc)",
                                                        &theme,
                                                        modern,
                                                    )
                                                    .clicked()
                                                    {
                                                        self.show_settings = false;
                                                        self.recording_action_id = None;
                                                    }
                                                },
                                            );
                                        });
                                    },
                                );
                                ui.advance_cursor_after_rect(header_rect);

                                // Pestañas grandes
                                egui::Frame::none()
                                    .fill(theme.bg_void)
                                    .inner_margin(Margin::symmetric(10.0, 8.0))
                                    .show(ui, |ui| {
                                        ui.set_width(modal_w - 20.0);
                                        ui.columns(3, |cols| {
                                            let w0 = cols[0].available_width();
                                            if Self::retro_btn(
                                                &mut cols[0],
                                                "GENERAL",
                                                12.0,
                                                self.settings_tab == SettingsTab::General,
                                                &theme,
                                                Vec2::new(w0, 30.0),
                                                modern,
                                            )
                                            .clicked()
                                            {
                                                self.settings_tab = SettingsTab::General;
                                            }
                                            let w1 = cols[1].available_width();
                                            if Self::retro_btn(
                                                &mut cols[1],
                                                "ATAJOS",
                                                12.0,
                                                self.settings_tab == SettingsTab::Shortcuts,
                                                &theme,
                                                Vec2::new(w1, 30.0),
                                                modern,
                                            )
                                            .clicked()
                                            {
                                                self.settings_tab = SettingsTab::Shortcuts;
                                            }
                                            let w2 = cols[2].available_width();
                                            if Self::retro_btn(
                                                &mut cols[2],
                                                "INFO",
                                                12.0,
                                                self.settings_tab == SettingsTab::Info,
                                                &theme,
                                                Vec2::new(w2, 30.0),
                                                modern,
                                            )
                                            .clicked()
                                            {
                                                self.settings_tab = SettingsTab::Info;
                                            }
                                        });
                                    });

                                let sep_y = ui.cursor().top();
                                ui.painter().line_segment(
                                    [
                                        Pos2::new(ui.min_rect().left(), sep_y),
                                        Pos2::new(ui.min_rect().left() + modal_w, sep_y),
                                    ],
                                    Stroke::new(1.0_f32, theme.border),
                                );

                                let body_h = (modal_h - 90.0).max(150.0);
                                egui::Frame::none()
                                    .inner_margin(Margin::symmetric(14.0, 10.0))
                                    .show(ui, |ui| {
                                        egui::ScrollArea::vertical()
                                            .id_salt("settings_scroll")
                                            .max_height(body_h - 14.0)
                                            .show(ui, |ui| {
                                                let cw = (modal_w - 42.0).max(160.0);
                                                ui.set_min_width(cw);
                                                ui.set_max_width(cw);
                                                match self.settings_tab {
                                                    SettingsTab::General => {
                                                        self.render_tab_general(ui, ctx, &theme, modern);
                                                    }
                                                    SettingsTab::Shortcuts => {
                                                        self.render_tab_shortcuts(ui, &theme, modern);
                                                    }
                                                    SettingsTab::Info => {
                                                        self.render_tab_info(ui, &theme, modern);
                                                    }
                                                }
                                            });
                                    });
                            });
                    });
            });
    }

    fn section_title(ui: &mut egui::Ui, text: &str, theme: &ThemeDefinition, modern: bool) {
        let label = if modern {
            text.to_string()
        } else {
            format!("-- {} --", text)
        };
        ui.label(
            ui_text(label, 11.0, modern)
                .strong()
                .color(if modern { theme.border_hi } else { theme.text_dim }),
        );
        ui.add_space(4.0);
    }

    fn render_style_card(
        ui: &mut egui::Ui,
        title: &str,
        subtitle: &str,
        selected: bool,
        is_modern_card: bool,
        theme: &ThemeDefinition,
        modern_active: bool,
        width: f32,
    ) -> bool {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 52.0), Sense::click());
        let hovered = resp.hovered();
        let (bg, border, fg_title, fg_sub) = if is_modern_card {
            (
                if selected {
                    Color32::from_rgb(34, 30, 72)
                } else if hovered {
                    Color32::from_rgb(26, 24, 52)
                } else {
                    Color32::from_rgb(16, 16, 30)
                },
                if selected {
                    Color32::from_rgb(129, 140, 248)
                } else if hovered {
                    Color32::from_rgb(99, 102, 241)
                } else {
                    Color32::from_rgb(62, 62, 106)
                },
                Color32::from_rgb(236, 237, 250),
                Color32::from_rgb(165, 180, 252),
            )
        } else {
            (
                if selected {
                    Color32::from_rgb(29, 51, 34)
                } else if hovered {
                    Color32::from_rgb(20, 36, 24)
                } else {
                    Color32::from_rgb(10, 18, 12)
                },
                if selected {
                    Color32::from_rgb(184, 216, 182)
                } else if hovered {
                    Color32::from_rgb(124, 161, 133)
                } else {
                    Color32::from_rgb(58, 92, 67)
                },
                Color32::from_rgb(184, 216, 182),
                Color32::from_rgb(124, 161, 133),
            )
        };
        let card_round = Rounding::same(if is_modern_card || modern_active { 10.0 } else { 1.0 });
        let painter = ui.painter();
        painter.rect(
            rect,
            card_round,
            bg,
            Stroke::new(if selected { 1.8_f32 } else { 1.0_f32 }, border),
        );

        // Mini preview visual de cada estilo
        if is_modern_card {
            let colors = [
                Color32::from_rgb(245, 158, 11),
                Color32::from_rgb(52, 211, 153),
                Color32::from_rgb(168, 85, 247),
                Color32::from_rgb(56, 189, 248),
                Color32::from_rgb(163, 230, 53),
            ];
            for (i, c) in colors.iter().enumerate() {
                painter.circle_filled(
                    Pos2::new(rect.right() - 12.0 - (colors.len() - 1 - i) as f32 * 10.5, rect.top() + 16.0),
                    3.8,
                    *c,
                );
            }
        } else {
            let sw = Rect::from_min_size(Pos2::new(rect.right() - 28.0, rect.top() + 10.0), Vec2::new(16.0, 12.0));
            painter.rect(
                sw,
                Rounding::ZERO,
                Color32::from_rgb(184, 216, 182),
                Stroke::new(1.0_f32, Color32::from_rgb(58, 92, 67)),
            );
        }

        let g_t = painter.layout_no_wrap(
            title.to_string(),
            if is_modern_card {
                egui::FontId::proportional(13.0)
            } else {
                egui::FontId::monospace(12.5)
            },
            fg_title,
        );
        let g_s = painter.layout_no_wrap(
            subtitle.to_string(),
            ui_font(10.5, is_modern_card),
            fg_sub,
        );
        painter.galley(Pos2::new(rect.left() + 12.0, rect.top() + 9.0), g_t, fg_title);
        painter.galley(Pos2::new(rect.left() + 12.0, rect.top() + 29.0), g_s, fg_sub);

        if selected {
            let badge = Rect::from_min_size(Pos2::new(rect.right() - 14.0, rect.bottom() - 14.0), Vec2::splat(7.0));
            painter.rect_filled(badge, Rounding::same(if modern_active { 3.5 } else { 0.0 }), theme.border_hi);
        }

        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    fn render_tab_general(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        theme: &ThemeDefinition,
        modern: bool,
    ) {
        Self::section_title(ui, "ESTILO DE INTERFAZ", theme, modern);
        ui.columns(2, |cols| {
            let w0 = cols[0].available_width();
            if Self::render_style_card(
                &mut cols[0],
                "RETRO",
                "Verde pixelado clásico",
                self.config.ui_style == UiStyle::Retro,
                false,
                theme,
                modern,
                w0,
            ) {
                self.config.ui_style = UiStyle::Retro;
                if self.config.theme.eq_ignore_ascii_case("Indigo") {
                    self.config.theme = "Retro".to_string();
                }
                let nt = get_theme(&self.config.theme);
                self.last_applied_theme = self.config.theme.clone();
                self.last_applied_style = self.config.ui_style;
                apply_theme_visuals(ctx, nt, self.config.ui_style);
                self.save_config();
            }

            let w1 = cols[1].available_width();
            if Self::render_style_card(
                &mut cols[1],
                "MODERNO",
                "Morado e iconos de color",
                self.config.ui_style == UiStyle::Modern,
                true,
                theme,
                modern,
                w1,
            ) {
                self.config.ui_style = UiStyle::Modern;
                if self.config.theme.eq_ignore_ascii_case("Retro") {
                    self.config.theme = "Indigo".to_string();
                }
                let nt = get_theme(&self.config.theme);
                self.last_applied_theme = self.config.theme.clone();
                self.last_applied_style = self.config.ui_style;
                apply_theme_visuals(ctx, nt, self.config.ui_style);
                self.save_config();
            }
        });

        ui.add_space(10.0);
        Self::section_title(ui, "CAPTURA", theme, modern);
        ui.horizontal(|ui| {
            ui.label(ui_text("FPS", 12.0, modern).color(theme.text_main));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                for fps in [120u32, 60, 30] {
                    if Self::retro_btn(
                        ui,
                        &format!("{fps}"),
                        11.5,
                        self.config.target_fps == fps,
                        theme,
                        Vec2::new(54.0, 26.0),
                        modern,
                    )
                    .clicked()
                    {
                        self.config.target_fps = fps;
                        self.shared_capture.fps.store(fps, Ordering::Relaxed);
                        self.save_config();
                    }
                }
            });
        });
        ui.add_space(5.0);
        ui.horizontal(|ui| {
            ui.label(ui_text("ESCALADO", 12.0, modern).color(theme.text_main));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                for (mode, lbl) in [
                    (ScalingMode::NearestNeighbor, "NITIDO"),
                    (ScalingMode::Linear, "LINEAL"),
                    (ScalingMode::HighQuality, "ALTA"),
                ] {
                    if Self::retro_btn(
                        ui,
                        lbl,
                        11.5,
                        self.config.scaling_mode == mode,
                        theme,
                        Vec2::new(68.0, 26.0),
                        modern,
                    )
                    .clicked()
                    {
                        self.config.scaling_mode = mode;
                        self.save_config();
                    }
                }
            });
        });

        ui.add_space(10.0);
        Self::section_title(ui, "PALETA", theme, modern);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
            for t in AVAILABLE_THEMES {
                let selected = self.config.theme.eq_ignore_ascii_case(t.id);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(108.0, 27.0), Sense::click());
                let painter = ui.painter();
                painter.rect(
                    rect,
                    Rounding::same(if modern { 8.0 } else { 1.0 }),
                    if selected {
                        t.accent
                    } else if resp.hovered() {
                        t.bg_hover
                    } else {
                        t.bg_surface
                    },
                    Stroke::new(
                        1.0_f32,
                        if selected || resp.hovered() {
                            t.border_hi
                        } else {
                            t.border
                        },
                    ),
                );
                let swatch = Rect::from_min_size(
                    Pos2::new(rect.left() + 7.0, rect.center().y - 5.5),
                    Vec2::splat(11.0),
                );
                painter.rect(
                    swatch,
                    Rounding::same(if modern { 5.5 } else { 0.0 }),
                    if selected { t.bg_panel } else { t.accent },
                    Stroke::new(1.0_f32, t.border_hi),
                );
                let fg = if selected { t.accent_fg } else { t.text_main };
                let g = painter.layout_no_wrap(t.name.to_string(), ui_font(11.0, modern), fg);
                painter.galley(
                    Pos2::new(rect.left() + 24.0, rect.center().y - g.size().y * 0.5),
                    g,
                    fg,
                );
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.config.theme = t.id.to_string();
                    self.last_applied_theme = self.config.theme.clone();
                    apply_theme_visuals(ctx, t, self.config.ui_style);
                    self.save_config();
                }
            }
        });

        ui.add_space(10.0);
        Self::section_title(ui, "AL CERRAR DESTINO", theme, modern);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            for (action, lbl) in [
                (OnTargetCloseAction::Placeholder, "Espera"),
                (OnTargetCloseAction::SwitchToParent, "WhatsApp"),
                (OnTargetCloseAction::CloseApp, "Salir"),
            ] {
                if Self::retro_radio(ui, self.config.on_target_close_action == action, lbl, theme, modern) {
                    self.config.on_target_close_action = action;
                    self.save_config();
                }
            }
        });

        ui.add_space(10.0);
        Self::section_title(ui, "SISTEMA", theme, modern);
        if Self::retro_toggle_row(ui, "Recordar estado", &mut self.config.remember_state, theme, modern) {
            self.save_config();
        }
        ui.add_space(5.0);
        if Self::retro_toggle_row(ui, "Inicio Windows", &mut self.auto_start_enabled, theme, modern) {
            set_auto_start(self.auto_start_enabled);
        }
        ui.add_space(6.0);
        if Self::retro_checkbox(
            ui,
            &mut self.config.sync_target_size,
            "Sincronizar app real en modo Ventana",
            theme,
            modern,
        ) {
            self.save_config();
        }
    }

    fn render_tab_shortcuts(&mut self, ui: &mut egui::Ui, theme: &ThemeDefinition, modern: bool) {
        ui.label(
            ui_text("Clic en tecla para grabar (ESC cancela)", 11.0, modern).color(theme.text_dim),
        );
        ui.add_space(8.0);

        let mut clicked_id = None;
        for id in SHORTCUT_ORDER {
            if let Some(sc) = self.config.shortcuts.get(*id) {
                ui.horizontal(|ui| {
                    ui.label(ui_text(&sc.name, 12.0, modern).color(theme.text_main));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let is_rec = self.recording_action_id.as_deref() == Some(*id);
                        let text = if is_rec {
                            "PULSA TECLAS...".to_string()
                        } else {
                            sc.display_text.clone()
                        };
                        if Self::retro_btn(ui, &text, 11.0, is_rec, theme, Vec2::new(158.0, 26.0), modern)
                            .clicked()
                        {
                            clicked_id = Some((*id).to_string());
                        }
                    });
                });
                ui.add_space(4.0);
            }
        }
        if let Some(id) = clicked_id {
            self.recording_action_id = Some(id);
        }

        ui.add_space(12.0);
        if Self::retro_btn(ui, "RESTABLECER", 11.5, false, theme, Vec2::new(140.0, 28.0), modern).clicked() {
            self.config.shortcuts = default_shortcuts();
            self.recording_action_id = None;
            self.save_config();
        }
    }

    fn render_tab_info(&self, ui: &mut egui::Ui, theme: &ThemeDefinition, modern: bool) {
        ui.vertical_centered(|ui| {
            ui.add_space(10.0);
            let (box_r, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
            ui.painter().rect(
                box_r,
                Rounding::same(if modern { 12.0 } else { 1.0 }),
                theme.bg_void,
                Stroke::new(1.0_f32, theme.border_hi),
            );
            if let Some(logo) = &self.logo_texture {
                ui.painter().image(
                    logo.id(),
                    box_r.shrink(9.0),
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            ui.add_space(10.0);
            ui.label(
                ui_text("ALWAYSROTATE v2.0", 16.0, modern)
                    .strong()
                    .color(theme.text_main),
            );
            ui.add_space(4.0);
            ui.label(
                ui_text("Rotador interactivo de ventanas", 11.5, modern).color(theme.text_dim),
            );
            ui.add_space(12.0);
            egui::Frame::none()
                .fill(theme.bg_void)
                .rounding(Rounding::same(if modern { 10.0 } else { 0.0 }))
                .stroke(Stroke::new(1.0_f32, theme.border))
                .inner_margin(Margin::symmetric(16.0, 12.0))
                .show(ui, |ui| {
                    ui.set_width(340.0);
                    for (k, v) in [
                        ("CLIC", "Interactuar"),
                        ("ARRASTRAR", "Mover (>5 px)"),
                        ("BARRA / MARCO", "Mover ventana"),
                        ("BORDES", "Redimensionar"),
                        ("DOBLE CLIC", "Abrir / Alt: ajustar"),
                        ("ESC", "Salir Ventana/Completa"),
                    ] {
                        ui.horizontal(|ui| {
                            ui.label(
                                ui_text(k, 11.0, modern)
                                    .strong()
                                    .color(theme.border_hi),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(ui_text(v, 11.0, modern).color(theme.text_main));
                                },
                            );
                        });
                        ui.add_space(3.0);
                    }
                });
            ui.add_space(14.0);
            if Self::retro_btn(
                ui,
                "ROCAMAN.VERCEL.APP",
                12.0,
                true,
                theme,
                Vec2::new(205.0, 32.0),
                modern,
            )
            .clicked()
            {
                open_url("https://rocaman.vercel.app/");
            }
        });
    }
}

impl eframe::App for AlwaysRotateApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.ensure_my_hwnd();
        // Red de seguridad: si llega PointerGone tardío mientras el cursor sigue físicamente
        // encima de AlwaysRotate, restauramos el hover para que egui-winit no descarte clics.
        if self.my_hwnd != 0
            && !IS_SIMULATING_INPUT.load(Ordering::Acquire)
            && self.window_drag_origin.is_none()
            && self.window_resize_origin.is_none()
            && self.bubble_drag_origin.is_none()
            && ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::PointerGone)))
        {
            if let Some((cx, cy)) = get_cursor_pos() {
                if is_cursor_over_window(self.my_hwnd, cx, cy) {
                    restore_cursor_hover(self.my_hwnd, cx, cy);
                }
            }
        }
        let esc_handled_global = self.process_global_shortcuts(ctx);

        if self.last_applied_theme != self.config.theme
            || self.last_applied_style != self.config.ui_style
        {
            let t = get_theme(&self.config.theme);
            apply_theme_visuals(ctx, t, self.config.ui_style);
            self.last_applied_theme = self.config.theme.clone();
            self.last_applied_style = self.config.ui_style;
        }

        if !esc_handled_global && ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.recording_action_id.is_some() {
                self.recording_action_id = None;
            } else if self.show_settings {
                self.show_settings = false;
            } else if self.show_window_dropdown {
                self.show_window_dropdown = false;
            } else if self.view_state != ViewState::Normal {
                self.set_view_state(ViewState::Normal, ctx);
            }
        }

        // PRIORIDAD 1: Si ya se está arrastrando la ventana, NO soltar jamás hasta levantar el botón
        if let Some((cx0, cy0, wx0, wy0)) = self.window_drag_origin {
            if is_left_mouse_down() {
                if let Some((cx, cy)) = get_cursor_pos() {
                    move_window_to(self.my_hwnd, wx0 + (cx - cx0), wy0 + (cy - cy0));
                    ctx.request_repaint();
                }
            } else {
                self.window_drag_origin = None;
            }
        }

        // PRIORIDAD 2: Redimensionado desde los 8 bordes y esquinas (solo si no hay drag activo)
        let over_resize_border = self.handle_border_resize(ctx);

        if ctx.input(|i| i.pointer.delta().length_sq() > 0.1) {
            self.last_mouse_move = Instant::now();
        }

        if self.target_hwnd != 0 {
            if !is_window_valid(self.target_hwnd) {
                self.failed_capture_count += 1;
                if self.failed_capture_count > 5 {
                    self.handle_target_window_closed(ctx);
                }
            } else {
                self.failed_capture_count = 0;
            }
        }

        let mut latest_frame: Option<CapturedFrame> = None;
        while let Ok(f) = self.frame_rx.try_recv() {
            latest_frame = Some(f);
        }
        if let Some(frame) = latest_frame {
            self.last_target_width = frame.target_width;
            self.last_target_height = frame.target_height;
            let color_img = ColorImage::from_rgba_unmultiplied(
                [frame.width as usize, frame.height as usize],
                &frame.rgba,
            );
            let tex_opts = match self.config.scaling_mode {
                ScalingMode::NearestNeighbor => TextureOptions::NEAREST,
                _ => TextureOptions::LINEAR,
            };
            if let Some(tex) = &mut self.frame_texture {
                tex.set(color_img, tex_opts);
            } else {
                self.frame_texture =
                    Some(ctx.load_texture("captured_window", color_img, tex_opts));
            }
        }

        if self.is_always_on_top && self.topmost_check_timer.elapsed() > Duration::from_secs(2) {
            self.topmost_check_timer = Instant::now();
            if self.my_hwnd != 0 {
                enforce_topmost(self.my_hwnd, true);
            }
        }

        if self.view_state == ViewState::Normal {
            let screen = ctx.screen_rect().size();
            if screen.x >= 460.0
                && screen.y >= 300.0
                && ((screen.x - self.last_saved_size.0).abs() > 4.0
                    || (screen.y - self.last_saved_size.1).abs() > 4.0)
            {
                self.last_saved_size = (screen.x, screen.y);
                self.config.window_width = screen.x;
                self.config.window_height = screen.y;
            }
        }

        let theme = get_theme(&self.config.theme).clone();
        if self.view_state == ViewState::Normal {
            egui::TopBottomPanel::top("top_bar")
                .frame(egui::Frame::none())
                .show(ctx, |ui| {
                    self.render_top_bar(ui, ctx, over_resize_border);
                });
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(theme.bg_void))
            .show(ctx, |ui| {
                self.render_viewport(ui, ctx, over_resize_border);
            });

        // Borde exterior continuo en los 4 lados (sin recorte de panel)
        if self.view_state != ViewState::Fullscreen {
            let sr = ctx.screen_rect();
            let modern = self.config.ui_style == UiStyle::Modern;
            let frame_painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Middle,
                egui::Id::new("outer_window_border"),
            ));
            frame_painter.rect_stroke(
                sr.shrink(1.0),
                Rounding::ZERO,
                Stroke::new(
                    if modern { 1.5_f32 } else { 2.0_f32 },
                    if modern { theme.border } else { theme.border_hi },
                ),
            );
        }

        self.render_floating_bubble(ctx);
        self.render_settings_window(ctx);

        if self.target_hwnd != 0 {
            let interval = Duration::from_micros(1_000_000 / self.config.target_fps.max(15) as u64);
            ctx.request_repaint_after(interval);
        } else if self.pending_repaint_frames > 0 {
            self.pending_repaint_frames -= 1;
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if self.view_state != ViewState::Normal && self.zen_menu_visible {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.shared_capture.running.store(false, Ordering::Relaxed);
        if self.ghosted_hwnd != 0 {
            set_window_ghost(self.ghosted_hwnd, false);
        }
        self.save_config();
    }
}

fn load_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?;
    let rgba = img.to_rgba8();
    Some(egui::IconData {
        rgba: rgba.to_vec(),
        width: rgba.width(),
        height: rgba.height(),
    })
}

fn main() -> eframe::Result<()> {
    let cfg = AppConfig::load();
    let mut viewport = ViewportBuilder::default()
        .with_title("AlwaysRotate")
        .with_inner_size([cfg.window_width, cfg.window_height])
        .with_min_inner_size([460.0, 300.0])
        .with_decorations(false)
        .with_always_on_top();

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "AlwaysRotate",
        options,
        Box::new(|cc| Ok(Box::new(AlwaysRotateApp::new(cc)))),
    )
}
