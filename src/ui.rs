//! The lumen UI (separate process: `lumen.exe --ui`).
//!
//! It doesn't control anything directly. It writes settings to lumen.toml and
//! lumen-creations.toml, and the service picks them up within ~250 ms.
//! Closing the window frees all of its memory.
//! UI look (skin, accent colors, scale ...) is stored in lumen-ui.toml.

use crate::config::{self, effect_from, effect_info, Creation, EffectCfg, LayerCfg, EFFECTS};
use crate::effects::{hsv, Blend, Ctx, Effect, Rgb, ScreenGrid};
use crate::i18n::{self, t, tf, Script, LANGS};
use crate::themes::{self, THEMES};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CursorIcon, FontId, Margin, Pos2, Rect, Rounding, Sense,
    Stroke, TextureHandle,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::Duration;

// Skins

#[derive(Clone, Copy, PartialEq)]
struct Skin {
    light: bool,
    bg: Color32,
    sidebar: Color32,
    card: Color32,
    card_hover: Color32,
    border: Color32,
    slot: Color32,
    led_bg: Color32,
    text: Color32,
    muted: Color32,
    accent: Color32,
    accent2: Color32,
    accent3: Color32,
    radius: f32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

const MIDNIGHT: Skin = Skin {
    light: false,
    bg: rgb(0x0b0f17),
    sidebar: rgb(0x0d121e),
    card: rgb(0x141b2b),
    card_hover: rgb(0x1a2337),
    border: rgb(0x222c42),
    slot: rgb(0x121724),
    led_bg: rgb(0x080b12),
    text: rgb(0xe6e9f2),
    muted: rgb(0x8b93a7),
    accent: rgb(0xe88ad1),
    accent2: rgb(0x7fb2ff),
    accent3: rgb(0x9a7bff),
    radius: 14.0,
};

const SKINS: [(&str, Skin); 5] = [
    ("midnight", MIDNIGHT),
    (
        "amoled",
        Skin {
            light: false,
            bg: rgb(0x000000),
            sidebar: rgb(0x07080c),
            card: rgb(0x0e1016),
            card_hover: rgb(0x161923),
            border: rgb(0x1f2330),
            slot: rgb(0x11131a),
            led_bg: rgb(0x030305),
            text: rgb(0xeef0f6),
            muted: rgb(0x8a90a2),
            accent: rgb(0xff4fd8),
            accent2: rgb(0x00e5ff),
            accent3: rgb(0x9a7bff),
            radius: 14.0,
        },
    ),
    (
        "graphite",
        Skin {
            light: false,
            bg: rgb(0x16171a),
            sidebar: rgb(0x1c1d21),
            card: rgb(0x232429),
            card_hover: rgb(0x2c2d33),
            border: rgb(0x36383f),
            slot: rgb(0x2a2b30),
            led_bg: rgb(0x121316),
            text: rgb(0xececf1),
            muted: rgb(0x9a9ca6),
            accent: rgb(0xf2a65a),
            accent2: rgb(0x6fc3df),
            accent3: rgb(0xc98bff),
            radius: 10.0,
        },
    ),
    (
        "ocean",
        Skin {
            light: false,
            bg: rgb(0x061a24),
            sidebar: rgb(0x08202c),
            card: rgb(0x0c2a38),
            card_hover: rgb(0x113647),
            border: rgb(0x1a4558),
            slot: rgb(0x0e3040),
            led_bg: rgb(0x04131b),
            text: rgb(0xe6f6fb),
            muted: rgb(0x85a9b8),
            accent: rgb(0x00e5ff),
            accent2: rgb(0x3a6bff),
            accent3: rgb(0x2ef2c5),
            radius: 16.0,
        },
    ),
    (
        "light",
        Skin {
            light: true,
            bg: rgb(0xf3f4f8),
            sidebar: rgb(0xffffff),
            card: rgb(0xffffff),
            card_hover: rgb(0xeef0f6),
            border: rgb(0xdcdfe8),
            slot: rgb(0x2a2e3a),
            led_bg: rgb(0x1a1d26),
            text: rgb(0x1b1e27),
            muted: rgb(0x6b7183),
            accent: rgb(0xd6409f),
            accent2: rgb(0x3b6ef5),
            accent3: rgb(0x7a4cf0),
            radius: 14.0,
        },
    ),
];

static SKIN: RwLock<Skin> = RwLock::new(MIDNIGHT);

fn sk() -> Skin {
    *SKIN.read().unwrap_or_else(|e| e.into_inner())
}

/// Personal UI settings (lumen-ui.toml).
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
struct UiPrefs {
    skin: String,
    accent1: Option<String>,
    accent2: Option<String>,
    radius: Option<f32>,
    zoom: f32,
    compact: bool,
    banner: bool,
    animations: bool,
    splash: bool,
    sound: bool,
}

impl Default for UiPrefs {
    fn default() -> Self {
        UiPrefs {
            skin: "midnight".into(),
            accent1: None,
            accent2: None,
            radius: None,
            zoom: 1.0,
            compact: false,
            banner: true,
            animations: true,
            splash: true,
            sound: true,
        }
    }
}

impl UiPrefs {
    fn path(cfg: &Path) -> PathBuf {
        cfg.with_file_name("lumen-ui.toml")
    }

    fn load(cfg: &Path) -> UiPrefs {
        std::fs::read_to_string(Self::path(cfg))
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn save(&self, cfg: &Path) {
        if let Ok(text) = toml::to_string_pretty(self) {
            let _ = std::fs::write(Self::path(cfg), format!("# lumen – Darstellung\n\n{text}"));
        }
    }

    fn skin(&self) -> Skin {
        let mut s = SKINS
            .iter()
            .find(|(id, _)| *id == self.skin)
            .map(|(_, s)| *s)
            .unwrap_or(MIDNIGHT);
        let hex = |o: &Option<String>| o.as_deref().and_then(Rgb::from_hex).map(c32);
        if let Some(c) = hex(&self.accent1) {
            s.accent = c;
        }
        if let Some(c) = hex(&self.accent2) {
            s.accent2 = c;
        }
        if let Some(r) = self.radius {
            s.radius = r.clamp(0.0, 28.0);
        }
        s
    }
}

fn apply_style(ctx: &egui::Context, prefs: &UiPrefs) {
    let s = prefs.skin();
    *SKIN.write().unwrap_or_else(|e| e.into_inner()) = s;
    let mut style = (*ctx.style()).clone();
    let mut v = if s.light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    v.panel_fill = s.bg;
    v.window_fill = s.card;
    v.extreme_bg_color = if s.light { rgb(0xe9ebf2) } else { s.led_bg };
    v.faint_bg_color = s.card;
    v.override_text_color = Some(s.text);
    v.selection.bg_fill = s.accent;
    v.selection.stroke = Stroke::new(1.0, if s.light { Color32::WHITE } else { s.text });
    v.hyperlink_color = s.accent2;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, s.border);
    v.widgets.inactive.bg_fill = s.card_hover;
    v.widgets.inactive.weak_bg_fill = s.card;
    v.widgets.hovered.bg_fill = lerp32(s.card_hover, s.accent, 0.15);
    v.widgets.hovered.weak_bg_fill = s.card_hover;
    v.widgets.active.bg_fill = s.accent;
    let r = Rounding::same((s.radius * 0.6).min(10.0));
    v.widgets.inactive.rounding = r;
    v.widgets.hovered.rounding = r;
    v.widgets.active.rounding = r;
    v.widgets.open.rounding = r;
    v.window_rounding = Rounding::same(s.radius);
    v.menu_rounding = Rounding::same(s.radius * 0.6);
    v.slider_trailing_fill = true;
    style.visuals = v;
    style.spacing.item_spacing = vec2(10.0, 8.0);
    style.spacing.slider_width = 170.0;
    ctx.set_style(style);
    ctx.set_zoom_factor(prefs.zoom.clamp(0.7, 1.8));
}

// Fonts

/// Loads Windows fonts for Japanese, Chinese and Korean on demand,
/// so they only cost memory when actually needed.
#[derive(Default)]
struct Fonts {
    loaded: Vec<(Script, Vec<u8>)>,
}

impl Fonts {
    fn candidates(script: Script) -> &'static [&'static str] {
        match script {
            Script::Latin => &[],
            Script::Japanese => &["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc"],
            Script::ChineseSimplified => &["msyh.ttc", "Deng.ttf", "simsun.ttc"],
            Script::ChineseTraditional => &["msjh.ttc", "mingliub.ttc", "msyh.ttc"],
            Script::Korean => &["malgun.ttf", "gulim.ttc"],
        }
    }

    fn ensure(&mut self, ctx: &egui::Context, scripts: &[Script]) {
        let mut changed = false;
        let dir = std::env::var("WINDIR")
            .map(|w| PathBuf::from(w).join("Fonts"))
            .unwrap_or_else(|_| PathBuf::from("C:\\Windows\\Fonts"));
        for &s in scripts {
            if s == Script::Latin || self.loaded.iter().any(|(l, _)| *l == s) {
                continue;
            }
            if let Some(bytes) = Self::candidates(s)
                .iter()
                .find_map(|f| std::fs::read(dir.join(f)).ok())
            {
                self.loaded.push((s, bytes));
                changed = true;
            }
        }
        if changed {
            let mut defs = egui::FontDefinitions::default();
            for (i, (_, bytes)) in self.loaded.iter().enumerate() {
                let name = format!("fallback{i}");
                defs.font_data
                    .insert(name.clone(), egui::FontData::from_owned(bytes.clone()));
                for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                    defs.families.entry(fam).or_default().push(name.clone());
                }
            }
            ctx.set_fonts(defs);
        }
    }
}

// Drawing helpers

fn c32(c: Rgb) -> Color32 {
    Color32::from_rgb(c.r, c.g, c.b)
}

fn lerp32(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgba_unmultiplied(
        l(a.r(), b.r()),
        l(a.g(), b.g()),
        l(a.b(), b.b()),
        l(a.a(), b.a()),
    )
}

fn with_alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

fn gradient_rect(painter: &egui::Painter, rect: Rect, left: Color32, right: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Letter-spaced text (for the "LUMEN" wordmark).
fn spaced_text(
    painter: &egui::Painter,
    left_center: Pos2,
    text: &str,
    size: f32,
    color: Color32,
) -> f32 {
    let font = FontId::proportional(size);
    let mut x = left_center.x;
    for ch in text.chars() {
        let g = painter.layout_no_wrap(ch.to_string(), font.clone(), color);
        let (w, h) = (g.size().x, g.size().y);
        painter.galley(pos2(x, left_center.y - h / 2.0), g, color);
        x += w + size * 0.28;
    }
    x - left_center.x
}

fn image(painter: &egui::Painter, tex: &TextureHandle, rect: Rect, tint: Color32) {
    painter.image(
        tex.id(),
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        tint,
    );
}

/// LED grid used as a live effect preview.
fn led_grid(
    painter: &egui::Painter,
    rect: Rect,
    effect: &Effect,
    ctx: &Ctx,
    cols: usize,
    rows: usize,
) {
    let s = sk();
    painter.rect_filled(rect, Rounding::same((s.radius * 0.6).min(10.0)), s.led_bg);
    let inner = rect.shrink(6.0);
    let cw = inner.width() / cols as f32;
    let ch = inner.height() / rows as f32;
    let slot = if s.light { rgb(0x2a2e3a) } else { s.slot };
    for r in 0..rows {
        for c in 0..cols {
            let x = if cols > 1 {
                c as f32 / (cols - 1) as f32
            } else {
                0.5
            };
            let y = if rows > 1 {
                r as f32 / (rows - 1) as f32
            } else {
                0.5
            };
            let col = effect.color_at(ctx, x, y);
            let lum = col.r.max(col.g).max(col.b) as f32 / 255.0;
            let fill = lerp32(slot, c32(col), (lum * 1.6).min(1.0));
            let cell = Rect::from_min_size(
                pos2(inner.left() + c as f32 * cw, inner.top() + r as f32 * ch),
                vec2(cw, ch),
            )
            .shrink(1.2);
            painter.rect_filled(cell, Rounding::same(2.5), fill);
        }
    }
}

/// Fake "screen" for the Screen Ambience preview.
fn fake_screen(t: f32) -> ScreenGrid {
    let (w, h) = (12, 4);
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let fx = x as f32 / w as f32;
            let hue = 200.0 + 90.0 * (t * 0.35 + fx * 3.0 + y as f32 * 0.4).sin();
            let c = hsv(hue, 0.75, 0.55 + 0.35 * (t * 0.5 + fx * 2.0).sin().abs());
            px.push([c.r as f32, c.g as f32, c.b as f32]);
        }
    }
    ScreenGrid { w, h, px }
}

fn card_frame() -> egui::Frame {
    let s = sk();
    egui::Frame::none()
        .fill(s.card)
        .rounding(Rounding::same(s.radius))
        .stroke(Stroke::new(1.0, s.border))
        .inner_margin(Margin::same(18.0))
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(text)
            .size(22.0)
            .strong()
            .color(sk().text),
    );
    ui.add_space(8.0);
}

fn muted(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text.into()).color(sk().muted)
}

fn accent_button(ui: &mut egui::Ui, text: &str, filled: bool) -> egui::Response {
    let s = sk();
    let fg = if filled {
        if s.light {
            Color32::WHITE
        } else {
            s.bg
        }
    } else {
        s.text
    };
    ui.add(
        egui::Button::new(egui::RichText::new(text).color(fg).strong())
            .fill(if filled { s.accent } else { s.card_hover })
            .stroke(Stroke::new(1.0, if filled { s.accent } else { s.border }))
            .rounding(Rounding::same((s.radius * 0.6).min(10.0)))
            .min_size(vec2(0.0, 32.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

// Effect controls

fn slider_row(
    ui: &mut egui::Ui,
    label: &str,
    v: &mut Option<f32>,
    range: std::ops::RangeInclusive<f32>,
    default: f32,
) -> bool {
    ui.label(muted(label));
    let mut x = v.unwrap_or(default);
    let changed = ui
        .add(egui::Slider::new(&mut x, range).show_value(false))
        .changed();
    if changed {
        *v = Some(x);
    }
    ui.end_row();
    changed
}

fn color_button(ui: &mut egui::Ui, v: &mut Option<String>, fallback: Rgb) -> bool {
    let c = v.as_deref().and_then(Rgb::from_hex).unwrap_or(fallback);
    let mut arr = [c.r, c.g, c.b];
    if egui::color_picker::color_edit_button_srgb(ui, &mut arr).changed() {
        *v = Some(Rgb::new(arr[0], arr[1], arr[2]).to_hex());
        return true;
    }
    false
}

/// All controls of an effect. Returns whether anything changed.
fn effect_params(ui: &mut egui::Ui, eff: &mut EffectCfg, salt: &str) -> bool {
    let Some(info) = effect_info(&eff.kind) else {
        return false;
    };
    let u = info.uses;
    let mut changed = false;
    egui::Grid::new(format!("params-{salt}"))
        .num_columns(2)
        .spacing(vec2(24.0, 12.0))
        .show(ui, |ui| {
            if u.color {
                ui.label(muted(t("p.color")));
                ui.horizontal(|ui| {
                    if color_button(ui, &mut eff.color, Rgb::new(43, 43, 255)) {
                        eff.use_theme = Some(false);
                        changed = true;
                    }
                    for hex in [
                        "#2b2bff", "#ff2bd6", "#00e5ff", "#ff2a00", "#38ff6a", "#ffffff", "#ffb000",
                    ] {
                        let c = Rgb::from_hex(hex).unwrap_or_default();
                        let (r, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                        ui.painter().circle_filled(r.center(), 9.0, c32(c));
                        if resp.hovered() {
                            ui.painter().circle_stroke(
                                r.center(),
                                10.5,
                                Stroke::new(1.5, sk().text),
                            );
                        }
                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            eff.color = Some(hex.to_string());
                            eff.use_theme = Some(false);
                            changed = true;
                        }
                    }
                });
                ui.end_row();
            }
            if u.theme || u.theme_optional {
                ui.label(muted(t("p.theme")));
                ui.horizontal(|ui| {
                    if u.theme_optional {
                        let mut on = eff.use_theme.unwrap_or(false);
                        if ui.checkbox(&mut on, t("p.use_theme")).changed() {
                            eff.use_theme = Some(on);
                            changed = true;
                        }
                    }
                    let cur = eff
                        .theme
                        .clone()
                        .unwrap_or_else(|| themes::DEFAULT_THEME.into());
                    let mut sel = cur.clone();
                    egui::ComboBox::new(format!("theme-{salt}"), "")
                        .selected_text(themes::get(&cur).name)
                        .show_ui(ui, |ui| {
                            for th in THEMES {
                                ui.selectable_value(&mut sel, th.id.to_string(), th.name);
                            }
                        });
                    if sel != cur {
                        eff.theme = Some(sel);
                        if u.theme_optional {
                            eff.use_theme = Some(true);
                        }
                        changed = true;
                    }
                });
                ui.end_row();
            }
            if u.gradient {
                ui.label(muted(t("p.from")));
                changed |= color_button(ui, &mut eff.from, Rgb::new(0, 229, 255));
                ui.end_row();
                ui.label(muted(t("p.to")));
                changed |= color_button(ui, &mut eff.to, Rgb::new(255, 79, 216));
                ui.end_row();
            }
            if u.speed {
                changed |= slider_row(ui, t("p.speed"), &mut eff.speed, 0.05..=3.0, 0.5);
            }
            if u.width {
                changed |= slider_row(ui, t("p.width"), &mut eff.width, 0.2..=4.0, 1.0);
            }
            if u.stripes {
                changed |= slider_row(ui, t("p.bands"), &mut eff.bands, 1.0..=12.0, 3.0);
                changed |= slider_row(ui, t("p.duty"), &mut eff.duty, 0.1..=0.9, 0.5);
                changed |= slider_row(ui, t("p.softness"), &mut eff.softness, 0.0..=1.0, 0.3);
            }
            if u.density {
                changed |= slider_row(ui, t("p.density"), &mut eff.density, 0.02..=0.8, 0.25);
            }
            if u.tail {
                changed |= slider_row(ui, t("p.tail"), &mut eff.tail, 0.05..=1.0, 0.35);
            }
            if u.saturation {
                changed |= slider_row(ui, t("p.saturation"), &mut eff.saturation, 0.0..=1.5, 0.6);
            }
        });
    changed
}

// Status from the service

#[derive(Default)]
struct Status {
    ram_kb: u64,
    admin: bool,
    /// Name, LED count, app that currently owns the device
    devices: Vec<(String, usize, Option<String>)>,
    /// Raw rules of the other RGB apps that are running right now
    apps: Vec<String>,
    found: bool,
}

fn read_status() -> Status {
    let mut s = Status::default();
    let Ok(text) = std::fs::read_to_string(crate::engine::status_path()) else {
        return s;
    };
    s.found = true;
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("ram_kb=") {
            s.ram_kb = v.trim().parse().unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("admin=") {
            s.admin = v.trim() == "1";
        } else if let Some(v) = line.strip_prefix("device=") {
            let parts: Vec<&str> = v.split('|').collect();
            let name = parts.first().copied().unwrap_or("").to_string();
            let leds = parts
                .get(1)
                .and_then(|n| n.trim().parse().ok())
                .unwrap_or(0);
            let held = parts
                .get(2)
                .and_then(|st| st.strip_prefix("held:"))
                .map(String::from);
            s.devices.push((name, leds, held));
        } else if let Some(v) = line.strip_prefix("app=") {
            s.apps.push(v.trim().to_string());
        }
    }
    s
}

// App

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Home,
    Effects,
    Themes,
    Studio,
    Devices,
    Appearance,
    Settings,
}

enum LayerAction {
    Up(usize),
    Down(usize),
    Remove(usize),
}

pub struct App {
    cfg_path: PathBuf,
    page: Page,
    eff: EffectCfg,
    brightness: f32,
    fps: u32,
    language: String,
    d_led1: usize,
    d_led2: usize,
    argb_order: String,
    rescan: u64,
    exclude: Vec<String>,
    yield_apps: Vec<String>,
    new_process: String,
    new_devices: String,
    prev_kind: String,
    filter: &'static str,
    status: Status,
    last_status_read: f64,
    service_seen: bool,
    pending: BTreeMap<(String, String), String>,
    last_flush: f64,
    creations: Vec<Creation>,
    selected: Option<u64>,
    creations_dirty: bool,
    prefs: UiPrefs,
    prefs_dirty: bool,
    /// Pending value of the scale slider (applied on release)
    zoom_edit: f32,
    fonts: Fonts,
    orb: TextureHandle,
    /// Where the orb sits in the sidebar (target of the intro flight)
    mark_rect: Rect,
    intro_active: bool,
    #[cfg(windows)]
    autostart: bool,
}

fn now_id() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1)
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> App {
        let cfg_path = config::config_path().unwrap_or_else(|_| PathBuf::from("lumen.toml"));
        let cfg = config::load(&cfg_path)
            .or_else(|_| config::parse(config::DEFAULT_CONFIG))
            .expect("default config is valid");
        i18n::set(&cfg.language);
        let prefs = UiPrefs::load(&cfg_path);
        apply_style(&cc.egui_ctx, &prefs);
        let mut fonts = Fonts::default();
        fonts.ensure(&cc.egui_ctx, &[i18n::current().script]);

        let tex = |name: &str, rgba: &[u8], size: [usize; 2]| {
            cc.egui_ctx.load_texture(
                name,
                egui::ColorImage::from_rgba_unmultiplied(size, rgba),
                egui::TextureOptions::LINEAR,
            )
        };
        let orb = tex("orb", crate::assets::ORB256, [256, 256]);
        if prefs.splash && prefs.sound {
            play_startup_sound();
        }
        let creations = config::load_creations(&cfg_path);

        App {
            page: Page::Home,
            eff: cfg.effect_raw.clone(),
            brightness: cfg.brightness,
            fps: cfg.fps,
            language: cfg.language.clone(),
            d_led1: cfg.gigabyte.d_led1,
            d_led2: cfg.gigabyte.d_led2,
            argb_order: cfg.gigabyte.argb_order.clone(),
            rescan: cfg.rescan,
            exclude: cfg.exclude.clone(),
            yield_apps: cfg.yield_apps.iter().map(|r| r.raw.clone()).collect(),
            new_process: String::new(),
            new_devices: String::new(),
            prev_kind: if cfg.effect_kind == "off" {
                "stripes".into()
            } else {
                cfg.effect_kind.clone()
            },
            filter: "cat.all",
            status: read_status(),
            last_status_read: 0.0,
            service_seen: false,
            pending: BTreeMap::new(),
            last_flush: 0.0,
            selected: creations.first().map(|c| c.id),
            creations,
            creations_dirty: false,
            zoom_edit: prefs.zoom,
            prefs,
            prefs_dirty: false,
            fonts,
            orb,
            mark_rect: Rect::NOTHING,
            intro_active: true,
            #[cfg(windows)]
            autostart: crate::autostart::is_enabled(),
            cfg_path,
        }
    }

    // Saving is batched so sliders don't hammer the disk

    fn set(&mut self, section: &str, key: &str, value: String) {
        self.pending
            .insert((section.to_string(), key.to_string()), value);
    }

    /// Writes all values of the current effect to [effect].
    fn write_effect(&mut self) {
        let e = self.eff.clone();
        self.set("effect", "type", config::toml_str(&e.kind));
        let strs = [
            ("color", &e.color),
            ("theme", &e.theme),
            ("from", &e.from),
            ("to", &e.to),
        ];
        for (k, v) in strs {
            if let Some(v) = v {
                self.set("effect", k, config::toml_str(v));
            }
        }
        if let Some(b) = e.use_theme {
            self.set("effect", "use_theme", b.to_string());
        }
        let nums = [
            ("speed", e.speed),
            ("width", e.width),
            ("bands", e.bands),
            ("duty", e.duty),
            ("softness", e.softness),
            ("density", e.density),
            ("tail", e.tail),
            ("saturation", e.saturation),
        ];
        for (k, v) in nums {
            if let Some(v) = v {
                self.set("effect", k, format!("{v:.3}"));
            }
        }
    }

    fn flush(&mut self, now: f64, force: bool) {
        if !force && now - self.last_flush < 0.15 {
            return;
        }
        self.last_flush = now;
        if !self.pending.is_empty() {
            let mut text = std::fs::read_to_string(&self.cfg_path)
                .unwrap_or_else(|_| config::DEFAULT_CONFIG.to_string());
            for ((section, key), value) in std::mem::take(&mut self.pending) {
                text = config::set_value_in(&text, &section, &key, &value);
            }
            let _ = std::fs::write(&self.cfg_path, text);
        }
        if self.creations_dirty {
            self.creations_dirty = false;
            let _ = config::save_creations(&self.cfg_path, &self.creations);
        }
        if self.prefs_dirty {
            self.prefs_dirty = false;
            self.prefs.save(&self.cfg_path);
        }
    }

    fn select_effect(&mut self, kind: &str) {
        self.eff.kind = kind.to_string();
        self.set("effect", "type", config::toml_str(kind));
        if kind != "off" {
            self.prev_kind = kind.to_string();
        }
    }

    fn select_theme(&mut self, id: &str) {
        self.eff.theme = Some(id.to_string());
        self.set("effect", "theme", config::toml_str(id));
        let uses = effect_info(&self.eff.kind)
            .map(|e| e.uses)
            .unwrap_or_default();
        if uses.theme_optional {
            self.eff.use_theme = Some(true);
            self.set("effect", "use_theme", "true".into());
        } else if !uses.theme {
            self.select_effect("theme_wave");
        }
    }

    fn effect_of(&self, kind: &str) -> Effect {
        let mut c = self.eff.clone();
        c.kind = kind.to_string();
        effect_from(&c, &self.creations)
    }

    fn kind_name(&self, kind: &str) -> String {
        if let Some(id) = kind.strip_prefix("custom:") {
            let id: u64 = id.parse().unwrap_or(0);
            return self
                .creations
                .iter()
                .find(|c| c.id == id)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| "?".into());
        }
        effect_info(kind)
            .map(|i| i.name().to_string())
            .unwrap_or_else(|| kind.to_string())
    }

    fn theme_in_use(&self) -> bool {
        effect_info(&self.eff.kind).is_some_and(|i| {
            i.uses.theme || (i.uses.theme_optional && self.eff.use_theme.unwrap_or(false))
        })
    }

    fn preview_t(&self, t: f32) -> f32 {
        if self.prefs.animations {
            t
        } else {
            1.5
        }
    }

    // Sidebar

    fn nav(&mut self, ui: &mut egui::Ui, ctx_t: f32) {
        let s = sk();
        let compact = self.prefs.compact;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
        let mark_size = 36.0;
        let mark_rect = Rect::from_center_size(
            pos2(
                if compact {
                    rect.center().x
                } else {
                    rect.left() + 20.0
                },
                rect.center().y,
            ),
            vec2(mark_size, mark_size),
        );
        self.mark_rect = mark_rect;
        if !self.intro_active {
            // the orb "breathes" slowly
            let breath = 1.0 + 0.04 * (ctx_t * 1.2).sin();
            for k in 0..4 {
                ui.painter().circle_filled(
                    mark_rect.center(),
                    mark_size * 0.5 * (1.05 + k as f32 * 0.12) * breath,
                    with_alpha(s.accent3, 0.05 * (1.0 - k as f32 / 4.0)),
                );
            }
            image(ui.painter(), &self.orb, mark_rect, Color32::WHITE);
        }
        if !compact {
            spaced_text(
                ui.painter(),
                pos2(rect.left() + 48.0, rect.center().y),
                "LUMEN",
                19.0,
                s.text,
            );
        }
        ui.add_space(14.0);

        let items = [
            (Page::Home, "🏠", "nav.home"),
            (Page::Effects, "✨", "nav.effects"),
            (Page::Themes, "🎨", "nav.themes"),
            (Page::Studio, "🔧", "nav.studio"),
            (Page::Devices, "🖥", "nav.devices"),
            (Page::Appearance, "👁", "nav.appearance"),
            (Page::Settings, "⚙", "nav.settings"),
        ];
        for (page, icon, key) in items {
            let selected = self.page == page;
            let (r, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
            let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
            let resp = if compact {
                resp.on_hover_text(t(key))
            } else {
                resp
            };
            let p = ui.painter();
            if selected || resp.hovered() {
                p.rect_filled(
                    r,
                    Rounding::same((s.radius * 0.65).min(10.0)),
                    if selected { s.card_hover } else { s.card },
                );
            }
            if selected {
                let bar = Rect::from_min_size(r.left_top() + vec2(0.0, 10.0), vec2(3.0, 20.0));
                p.rect_filled(bar, Rounding::same(2.0), s.accent);
            }
            let icon_x = if compact {
                r.center().x
            } else {
                r.left() + 18.0
            };
            p.text(
                pos2(icon_x, r.center().y),
                Align2::CENTER_CENTER,
                icon,
                FontId::proportional(16.0),
                if selected { s.accent } else { s.muted },
            );
            if !compact {
                p.text(
                    pos2(r.left() + 42.0, r.center().y),
                    Align2::LEFT_CENTER,
                    t(key),
                    FontId::proportional(15.0),
                    if selected { s.text } else { s.muted },
                );
            }
            if resp.clicked() {
                self.page = page;
            }
            ui.add_space(2.0);
        }

        if !compact {
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.add_space(4.0);
                let txt = if !self.status.found {
                    t("status.not_running").to_string()
                } else if self.status.ram_kb > 0 {
                    tf(
                        "status.ram",
                        format!("{:.1}", self.status.ram_kb as f32 / 1024.0),
                    )
                } else {
                    t("status.running").to_string()
                };
                ui.label(egui::RichText::new(txt).size(12.0).color(s.muted));
                let (dot, key) = if self.status.admin {
                    ("●", "status.admin")
                } else {
                    ("○", "status.limited")
                };
                ui.label(
                    egui::RichText::new(format!("{dot} {}", t(key)))
                        .size(12.0)
                        .color(if self.status.admin {
                            s.accent2
                        } else {
                            s.muted
                        }),
                );
            });
        }
    }

    fn banner(&self, ui: &mut egui::Ui) {
        let s = sk();
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        gradient_rect(ui.painter(), rect, s.accent, s.accent3);
        let msg = if self.status.ram_kb > 0 {
            tf(
                "banner.ram",
                format!("{:.1}", self.status.ram_kb as f32 / 1024.0),
            )
        } else {
            t("banner.default").to_string()
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            msg,
            FontId::proportional(14.0),
            Color32::WHITE,
        );
    }

    // Cards

    fn effect_card(
        &mut self,
        ui: &mut egui::Ui,
        kind: &str,
        name: &str,
        desc: &str,
        tag: &str,
        t: f32,
        grid: &ScreenGrid,
    ) {
        let s = sk();
        let (rect, resp) = ui.allocate_exact_size(vec2(232.0, 196.0), Sense::click());
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        let selected = self.eff.kind == kind;
        let p = ui.painter_at(rect.expand(2.0));
        p.rect(
            rect,
            Rounding::same(s.radius),
            if resp.hovered() { s.card_hover } else { s.card },
            Stroke::new(
                if selected { 2.0 } else { 1.0 },
                if selected { s.accent } else { s.border },
            ),
        );
        let prev = Rect::from_min_size(
            rect.min + vec2(10.0, 10.0),
            vec2(rect.width() - 20.0, 112.0),
        );
        let effect = self.effect_of(kind);
        led_grid(
            &p,
            prev,
            &effect,
            &Ctx {
                t,
                screen: Some(grid),
            },
            22,
            6,
        );
        let tag = tag.to_uppercase();
        let tg = p.layout_no_wrap(tag.clone(), FontId::proportional(10.0), s.accent);
        let tag_rect = Rect::from_min_size(
            pos2(prev.right() - tg.size().x - 18.0, prev.top() + 8.0),
            vec2(tg.size().x + 12.0, 18.0),
        );
        p.rect(
            tag_rect,
            Rounding::same(5.0),
            with_alpha(s.led_bg, 0.85),
            Stroke::new(1.0, s.accent),
        );
        p.text(
            tag_rect.center(),
            Align2::CENTER_CENTER,
            tag,
            FontId::proportional(10.0),
            s.accent,
        );
        p.text(
            pos2(rect.left() + 12.0, prev.bottom() + 20.0),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(16.0),
            s.text,
        );
        let d = p.layout(
            desc.to_string(),
            FontId::proportional(12.0),
            s.muted,
            rect.width() - 24.0,
        );
        p.galley(pos2(rect.left() + 12.0, prev.bottom() + 34.0), d, s.muted);
        if selected {
            p.circle_filled(
                pos2(rect.right() - 18.0, prev.bottom() + 20.0),
                5.0,
                s.accent,
            );
        }
        if resp.clicked() {
            self.select_effect(kind);
        }
    }

    fn builtin_card(&mut self, ui: &mut egui::Ui, id: &'static str, t: f32, grid: &ScreenGrid) {
        let info = effect_info(id).expect("Effekt im Katalog");
        self.effect_card(
            ui,
            id,
            info.name(),
            info.desc(),
            i18n::t(info.category),
            t,
            grid,
        );
    }

    fn theme_card(&mut self, ui: &mut egui::Ui, theme: &'static themes::Theme, t: f32) {
        let s = sk();
        let (rect, resp) = ui.allocate_exact_size(vec2(232.0, 168.0), Sense::click());
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        let active = self.eff.theme.as_deref().unwrap_or(themes::DEFAULT_THEME);
        let selected = active == theme.id && self.theme_in_use();
        let p = ui.painter_at(rect.expand(2.0));
        p.rect(
            rect,
            Rounding::same(s.radius),
            if resp.hovered() { s.card_hover } else { s.card },
            Stroke::new(
                if selected { 2.0 } else { 1.0 },
                if selected { s.accent2 } else { s.border },
            ),
        );
        let prev =
            Rect::from_min_size(rect.min + vec2(10.0, 10.0), vec2(rect.width() - 20.0, 80.0));
        let effect = Effect::ThemeWave {
            colors: theme.colors.to_vec(),
            speed: 0.6,
            width: 1.0,
        };
        led_grid(&p, prev, &effect, &Ctx { t, screen: None }, 22, 4);
        let mut x = rect.left() + 12.0;
        for c in theme.colors {
            p.circle_filled(pos2(x + 7.0, prev.bottom() + 18.0), 7.0, c32(*c));
            x += 19.0;
        }
        p.text(
            pos2(rect.left() + 12.0, prev.bottom() + 42.0),
            Align2::LEFT_CENTER,
            theme.name,
            FontId::proportional(16.0),
            s.text,
        );
        let d = p.layout(
            i18n::t(&format!("theme.{}.desc", theme.id)).to_string(),
            FontId::proportional(12.0),
            s.muted,
            rect.width() - 24.0,
        );
        p.galley(pos2(rect.left() + 12.0, prev.bottom() + 54.0), d, s.muted);
        if resp.clicked() {
            self.select_theme(theme.id);
        }
    }

    fn cards<F: FnMut(&mut Self, &mut egui::Ui)>(&mut self, ui: &mut egui::Ui, mut f: F) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(16.0, 16.0);
            f(self, ui);
        });
    }

    // Pages

    fn home(&mut self, ui: &mut egui::Ui, t: f32, grid: &ScreenGrid) {
        let s = sk();
        heading(ui, i18n::t("nav.home"));
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(w, 190.0), Sense::hover());
        let p = ui.painter();
        p.rect(
            rect,
            Rounding::same(s.radius + 2.0),
            s.card,
            Stroke::new(1.0, s.border),
        );
        let prev = Rect::from_min_size(
            rect.min + vec2(14.0, 14.0),
            vec2(rect.width() * 0.62, 162.0),
        );
        led_grid(
            p,
            prev,
            &self.effect_of(&self.eff.kind),
            &Ctx {
                t,
                screen: Some(grid),
            },
            48,
            8,
        );
        let tx = prev.right() + 24.0;
        p.text(
            pos2(tx, rect.top() + 34.0),
            Align2::LEFT_CENTER,
            i18n::t("home.active"),
            FontId::proportional(11.0),
            s.accent,
        );
        p.text(
            pos2(tx, rect.top() + 62.0),
            Align2::LEFT_CENTER,
            self.kind_name(&self.eff.kind),
            FontId::proportional(24.0),
            s.text,
        );
        let desc = if self.eff.kind.starts_with("custom:") {
            i18n::t("eff.custom.desc")
        } else {
            effect_info(&self.eff.kind).map(|i| i.desc()).unwrap_or("")
        };
        let d = p.layout(
            desc.to_string(),
            FontId::proportional(13.0),
            s.muted,
            rect.right() - tx - 16.0,
        );
        p.galley(pos2(tx, rect.top() + 84.0), d, s.muted);
        if self.theme_in_use() {
            let th = themes::get(self.eff.theme.as_deref().unwrap_or(themes::DEFAULT_THEME));
            p.text(
                pos2(tx, rect.bottom() - 30.0),
                Align2::LEFT_CENTER,
                tf("label.theme", th.name),
                FontId::proportional(13.0),
                s.accent2,
            );
        }

        ui.add_space(18.0);
        heading(ui, i18n::t("home.popular"));
        self.cards(ui, |app, ui| {
            for id in ["stripes", "ambience", "theme_wave", "twinkle"] {
                app.builtin_card(ui, id, t, grid);
            }
        });
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            heading(ui, i18n::t("home.themes"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if accent_button(ui, &format!("{}  ›", i18n::t("home.all")), false).clicked() {
                    self.page = Page::Themes;
                }
            });
        });
        self.cards(ui, |app, ui| {
            for th in THEMES.iter().take(4) {
                app.theme_card(ui, th, t);
            }
        });
    }

    fn effects_page(&mut self, ui: &mut egui::Ui, t: f32, grid: &ScreenGrid) {
        let s = sk();
        heading(ui, i18n::t("nav.effects"));
        ui.horizontal(|ui| {
            for f in [
                "cat.all",
                "cat.waves",
                "cat.ambient",
                "cat.classic",
                "cat.custom",
            ] {
                let sel = self.filter == f;
                let txt = egui::RichText::new(i18n::t(f)).size(14.0).color(if sel {
                    s.text
                } else {
                    s.muted
                });
                if ui
                    .add(
                        egui::Button::new(txt)
                            .fill(if sel { s.card_hover } else { s.card })
                            .stroke(Stroke::new(1.0, if sel { s.accent } else { s.border }))
                            .rounding(Rounding::same(16.0))
                            .min_size(vec2(84.0, 30.0)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    self.filter = f;
                }
            }
        });
        ui.add_space(14.0);
        let filter = self.filter;
        self.cards(ui, |app, ui| {
            for e in EFFECTS {
                if filter == "cat.all" || filter == e.category {
                    app.builtin_card(ui, e.id, t, grid);
                }
            }
            if filter == "cat.all" || filter == "cat.custom" {
                let list: Vec<(String, String)> = app
                    .creations
                    .iter()
                    .map(|c| (c.kind(), c.name.clone()))
                    .collect();
                for (kind, name) in list {
                    app.effect_card(
                        ui,
                        &kind,
                        &name,
                        i18n::t("eff.custom.desc"),
                        i18n::t("cat.custom"),
                        t,
                        grid,
                    );
                }
            }
        });
        if filter == "cat.custom" && self.creations.is_empty() {
            ui.label(muted(i18n::t("studio.empty")));
        }
        ui.add_space(22.0);

        if let Some(info) = effect_info(&self.eff.kind) {
            let mut eff = self.eff.clone();
            let mut changed = false;
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new(tf("params.title", info.name()))
                        .size(17.0)
                        .strong(),
                );
                ui.add_space(10.0);
                changed = effect_params(ui, &mut eff, "main");
            });
            if changed {
                self.eff = eff;
                self.write_effect();
            }
        }
    }

    fn themes_page(&mut self, ui: &mut egui::Ui, t: f32) {
        heading(ui, i18n::t("nav.themes"));
        ui.label(muted(i18n::t("themes.desc")));
        ui.add_space(14.0);
        self.cards(ui, |app, ui| {
            for th in THEMES {
                app.theme_card(ui, th, t);
            }
        });
    }

    fn studio_page(&mut self, ui: &mut egui::Ui, t: f32, grid: &ScreenGrid) {
        let s = sk();
        heading(ui, i18n::t("nav.studio"));
        ui.label(muted(i18n::t("studio.desc")));
        ui.add_space(14.0);

        ui.horizontal_top(|ui| {
            // list of custom effects
            ui.vertical(|ui| {
                ui.set_width(240.0);
                if accent_button(ui, &format!("+  {}", i18n::t("studio.new")), true).clicked() {
                    let mut cr = Creation {
                        id: now_id(),
                        name: format!(
                            "{} {}",
                            i18n::t("studio.default_name"),
                            self.creations.len() + 1
                        ),
                        layers: vec![LayerCfg::new("stripes")],
                    };
                    let mut glow = LayerCfg::new("comet");
                    glow.effect.use_theme = Some(true);
                    cr.layers.push(glow);
                    self.selected = Some(cr.id);
                    self.creations.push(cr);
                    self.creations_dirty = true;
                }
                ui.add_space(10.0);
                let mut clicked = None;
                for cr in &self.creations {
                    let selected = self.selected == Some(cr.id);
                    let (r, resp) = ui.allocate_exact_size(vec2(240.0, 64.0), Sense::click());
                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                    let p = ui.painter();
                    p.rect(
                        r,
                        Rounding::same(s.radius * 0.8),
                        if selected || resp.hovered() {
                            s.card_hover
                        } else {
                            s.card
                        },
                        Stroke::new(
                            if selected { 2.0 } else { 1.0 },
                            if selected { s.accent } else { s.border },
                        ),
                    );
                    p.text(
                        pos2(r.left() + 12.0, r.top() + 18.0),
                        Align2::LEFT_CENTER,
                        &cr.name,
                        FontId::proportional(14.0),
                        s.text,
                    );
                    let strip = Rect::from_min_max(
                        pos2(r.left() + 10.0, r.top() + 32.0),
                        pos2(r.right() - 10.0, r.bottom() - 8.0),
                    );
                    let effect = effect_from(
                        &EffectCfg {
                            kind: cr.kind(),
                            ..Default::default()
                        },
                        &self.creations,
                    );
                    led_grid(
                        p,
                        strip,
                        &effect,
                        &Ctx {
                            t,
                            screen: Some(grid),
                        },
                        24,
                        1,
                    );
                    if self.eff.kind == cr.kind() {
                        p.circle_filled(pos2(r.right() - 14.0, r.top() + 18.0), 4.5, s.accent);
                    }
                    if resp.clicked() {
                        clicked = Some(cr.id);
                    }
                    ui.add_space(8.0);
                }
                if let Some(id) = clicked {
                    self.selected = Some(id);
                }
                if self.creations.is_empty() {
                    ui.label(muted(i18n::t("studio.empty")));
                }
            });
            ui.add_space(18.0);

            // editor
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                let Some(idx) = self
                    .selected
                    .and_then(|id| self.creations.iter().position(|c| c.id == id))
                else {
                    return;
                };
                let kind = self.creations[idx].kind();
                let applied = self.eff.kind == kind;

                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(muted(i18n::t("studio.name")));
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut self.creations[idx].name)
                                    .desired_width(240.0),
                            )
                            .changed()
                        {
                            self.creations_dirty = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if accent_button(ui, i18n::t("studio.delete"), false).clicked() {
                                let removed = self.creations.remove(idx);
                                self.creations_dirty = true;
                                self.selected = self.creations.first().map(|c| c.id);
                                if self.eff.kind == removed.kind() {
                                    self.select_effect("stripes");
                                }
                                return;
                            }
                            if accent_button(ui, i18n::t("studio.duplicate"), false).clicked() {
                                let mut copy = self.creations[idx].clone();
                                copy.id = now_id();
                                copy.name = format!("{} ({})", copy.name, i18n::t("studio.copy"));
                                self.selected = Some(copy.id);
                                self.creations.push(copy);
                                self.creations_dirty = true;
                                return;
                            }
                            let label = if applied {
                                format!("✔  {}", i18n::t("studio.applied"))
                            } else {
                                i18n::t("studio.apply").to_string()
                            };
                            if accent_button(ui, &label, !applied).clicked() && !applied {
                                self.select_effect(&kind);
                            }
                        });
                    });
                    ui.add_space(12.0);
                    let w = ui.available_width();
                    let (r, _) = ui.allocate_exact_size(vec2(w, 120.0), Sense::hover());
                    let effect = effect_from(
                        &EffectCfg {
                            kind: kind.clone(),
                            ..Default::default()
                        },
                        &self.creations,
                    );
                    led_grid(
                        ui.painter(),
                        r,
                        &effect,
                        &Ctx {
                            t,
                            screen: Some(grid),
                        },
                        60,
                        6,
                    );
                });
                // after delete/duplicate idx might point to a different effect
                if self.creations.get(idx).map(|c| c.kind()) != Some(kind.clone()) {
                    return;
                }

                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new(i18n::t("studio.layers"))
                        .size(17.0)
                        .strong(),
                );
                ui.add_space(6.0);

                let n = self.creations[idx].layers.len();
                let mut action = None;
                let mut changed = false;
                for li in 0..n {
                    let layer = &mut self.creations[idx].layers[li];
                    card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            changed |= ui
                                .checkbox(&mut layer.enabled, "")
                                .on_hover_text(i18n::t("studio.enabled"))
                                .changed();
                            ui.label(egui::RichText::new(tf("studio.layer", li + 1)).strong());
                            ui.add_space(8.0);
                            let mut base = layer.effect.kind.clone();
                            egui::ComboBox::new(("base", li), "")
                                .selected_text(effect_info(&base).map(|i| i.name()).unwrap_or("?"))
                                .show_ui(ui, |ui| {
                                    for e in EFFECTS.iter().filter(|e| e.id != "off") {
                                        ui.selectable_value(&mut base, e.id.to_string(), e.name());
                                    }
                                });
                            if base != layer.effect.kind {
                                layer.effect.kind = base;
                                changed = true;
                            }
                            let mut blend = layer.blend.clone();
                            egui::ComboBox::new(("blend", li), "")
                                .selected_text(i18n::t(&format!("blend.{blend}")))
                                .show_ui(ui, |ui| {
                                    for b in Blend::ALL {
                                        ui.selectable_value(
                                            &mut blend,
                                            b.id().to_string(),
                                            i18n::t(&format!("blend.{}", b.id())),
                                        );
                                    }
                                });
                            if blend != layer.blend {
                                layer.blend = blend;
                                changed = true;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .small_button("✕")
                                        .on_hover_text(i18n::t("studio.remove"))
                                        .clicked()
                                    {
                                        action = Some(LayerAction::Remove(li));
                                    }
                                    if ui
                                        .small_button("↓")
                                        .on_hover_text(i18n::t("studio.down"))
                                        .clicked()
                                    {
                                        action = Some(LayerAction::Down(li));
                                    }
                                    if ui
                                        .small_button("↑")
                                        .on_hover_text(i18n::t("studio.up"))
                                        .clicked()
                                    {
                                        action = Some(LayerAction::Up(li));
                                    }
                                },
                            );
                        });
                        ui.add_space(8.0);
                        egui::Grid::new(("layer", li))
                            .num_columns(2)
                            .spacing(vec2(24.0, 12.0))
                            .show(ui, |ui| {
                                ui.label(muted(i18n::t("studio.opacity")));
                                changed |= ui
                                    .add(
                                        egui::Slider::new(&mut layer.opacity, 0.0..=1.0)
                                            .show_value(false),
                                    )
                                    .changed();
                                ui.end_row();
                                ui.label(muted(i18n::t("studio.range")));
                                ui.horizontal(|ui| {
                                    changed |= ui
                                        .add(
                                            egui::Slider::new(&mut layer.start, 0.0..=1.0)
                                                .show_value(false),
                                        )
                                        .changed();
                                    changed |= ui
                                        .add(
                                            egui::Slider::new(&mut layer.end, 0.0..=1.0)
                                                .show_value(false),
                                        )
                                        .changed();
                                });
                                ui.end_row();
                                ui.label(muted(i18n::t("studio.reverse")));
                                changed |= ui.checkbox(&mut layer.reverse, "").changed();
                                ui.end_row();
                            });
                        ui.add_space(6.0);
                        changed |= effect_params(ui, &mut layer.effect, &format!("layer{li}"));
                    });
                    ui.add_space(10.0);
                }
                let layers = &mut self.creations[idx].layers;
                match action {
                    Some(LayerAction::Up(i)) if i > 0 => {
                        layers.swap(i, i - 1);
                        changed = true;
                    }
                    Some(LayerAction::Down(i)) if i + 1 < layers.len() => {
                        layers.swap(i, i + 1);
                        changed = true;
                    }
                    Some(LayerAction::Remove(i)) => {
                        layers.remove(i);
                        changed = true;
                    }
                    _ => {}
                }
                if accent_button(ui, &format!("+  {}", i18n::t("studio.add_layer")), false)
                    .clicked()
                {
                    layers.push(LayerCfg::new("twinkle"));
                    changed = true;
                }
                if changed {
                    self.creations_dirty = true;
                }
            });
        });
    }

    fn devices_page(&mut self, ui: &mut egui::Ui, t: f32, grid: &ScreenGrid) {
        let s = sk();
        heading(ui, i18n::t("nav.devices"));
        if !self.status.found {
            ui.label(muted(i18n::t("dev.not_running")));
        } else if self.status.devices.is_empty() {
            ui.label(muted(i18n::t("dev.none")));
        }
        let effect = self.effect_of(&self.eff.kind);
        let devices = self.status.devices.clone();
        let mut exclude_now: Option<String> = None;
        for (name, leds, held) in &devices {
            let w = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(vec2(w, 74.0), Sense::hover());
            let p = ui.painter();
            p.rect(
                rect,
                Rounding::same(s.radius * 0.85),
                s.card,
                Stroke::new(1.0, s.border),
            );
            p.text(
                pos2(rect.left() + 16.0, rect.top() + 26.0),
                Align2::LEFT_CENTER,
                name,
                FontId::proportional(15.0),
                s.text,
            );
            let sub = match held {
                Some(app) => tf("dev.paused", app),
                None => tf("dev.leds", leds),
            };
            p.text(
                pos2(rect.left() + 16.0, rect.top() + 50.0),
                Align2::LEFT_CENTER,
                sub,
                FontId::proportional(12.0),
                if held.is_some() { s.accent2 } else { s.muted },
            );
            let strip = Rect::from_min_max(
                pos2(rect.left() + w * 0.52, rect.top() + 14.0),
                pos2(rect.right() - 14.0, rect.bottom() - 14.0),
            );
            if held.is_some() {
                p.rect_filled(strip, Rounding::same(8.0), s.led_bg);
            } else {
                led_grid(
                    p,
                    strip,
                    &effect,
                    &Ctx {
                        t,
                        screen: Some(grid),
                    },
                    (*leds).clamp(1, 40),
                    1,
                );
            }
            // "Controlled by lumen" toggle
            let toggle = Rect::from_min_max(
                pos2(rect.left() + w * 0.30, rect.top() + 22.0),
                pos2(rect.left() + w * 0.50, rect.bottom() - 22.0),
            );
            let mut on = true;
            if ui
                .put(toggle, egui::Checkbox::new(&mut on, i18n::t("dev.control")))
                .changed()
                && !on
            {
                exclude_now = Some(name.clone());
            }
            ui.add_space(10.0);
        }
        if let Some(name) = exclude_now {
            if !self.exclude.contains(&name) {
                self.exclude.push(name);
                let list = config::toml_list(&self.exclude);
                self.set("", "exclude", list);
            }
        }

        // excluded devices
        if !self.exclude.is_empty() {
            ui.add_space(4.0);
            let mut enable: Option<usize> = None;
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new(i18n::t("dev.excluded.title"))
                        .size(17.0)
                        .strong(),
                );
                ui.label(muted(i18n::t("dev.excluded.desc")));
                ui.add_space(6.0);
                for (i, name) in self.exclude.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(format!("⊘  {name}")).color(s.muted));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if accent_button(ui, i18n::t("dev.enable"), false).clicked() {
                                enable = Some(i);
                            }
                        });
                    });
                }
            });
            if let Some(i) = enable {
                self.exclude.remove(i);
                let list = config::toml_list(&self.exclude);
                self.set("", "exclude", list);
            }
        }

        // other RGB apps
        ui.add_space(14.0);
        self.apps_card(ui);

        ui.add_space(14.0);
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(i18n::t("dev.openrgb.title"))
                    .size(17.0)
                    .strong(),
            );
            ui.label(muted(i18n::t("dev.openrgb.desc")));
            ui.hyperlink_to(
                format!("{}  ›", i18n::t("dev.openrgb.link")),
                "https://openrgb.org",
            );
        });
        ui.add_space(14.0);
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(i18n::t("dev.gb.title"))
                    .size(17.0)
                    .strong(),
            );
            ui.label(muted(i18n::t("dev.gb.desc")));
            ui.add_space(8.0);
            egui::Grid::new("gb")
                .num_columns(2)
                .spacing(vec2(24.0, 10.0))
                .show(ui, |ui| {
                    for (label, key) in [("D_LED1", "d_led1"), ("D_LED2", "d_led2")] {
                        ui.label(muted(label));
                        let v = if key == "d_led1" {
                            &mut self.d_led1
                        } else {
                            &mut self.d_led2
                        };
                        let changed = ui
                            .add(egui::DragValue::new(v).range(0..=1024).suffix(" LEDs"))
                            .changed();
                        let val = *v;
                        if changed {
                            self.set("gigabyte", key, val.to_string());
                        }
                        ui.end_row();
                    }
                    ui.label(muted(i18n::t("dev.order")));
                    let shown = if self.argb_order.eq_ignore_ascii_case("auto") {
                        i18n::t("dev.auto").to_string()
                    } else {
                        self.argb_order.clone()
                    };
                    let before = self.argb_order.clone();
                    egui::ComboBox::new("argb-order", "")
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.argb_order,
                                "auto".to_string(),
                                i18n::t("dev.auto"),
                            );
                            for o in ["GRB", "RGB", "BRG", "BGR", "RBG", "GBR"] {
                                ui.selectable_value(&mut self.argb_order, o.to_string(), o);
                            }
                        });
                    if self.argb_order != before {
                        let o = self.argb_order.clone();
                        self.set("gigabyte", "argb_order", config::toml_str(&o));
                    }
                    ui.end_row();
                });
            ui.label(
                egui::RichText::new(i18n::t("dev.order.desc"))
                    .size(12.0)
                    .color(s.muted),
            );
        });
        ui.add_space(12.0);
        if accent_button(ui, &format!("🔄  {}", i18n::t("dev.rescan")), false).clicked() {
            self.rescan += 1;
            self.set("", "rescan", self.rescan.to_string());
        }
    }

    fn apps_card(&mut self, ui: &mut egui::Ui) {
        let s = sk();
        let before = self.yield_apps.clone();
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(i18n::t("apps.title"))
                    .size(17.0)
                    .strong(),
            );
            ui.label(muted(i18n::t("apps.desc")));
            ui.add_space(8.0);
            egui::Grid::new("apps")
                .num_columns(2)
                .spacing(vec2(24.0, 8.0))
                .show(ui, |ui| {
                    for (label, raw) in config::APP_PRESETS {
                        let mut on = self.yield_apps.iter().any(|r| r == raw);
                        if ui.checkbox(&mut on, *label).changed() {
                            if on {
                                self.yield_apps.push(raw.to_string());
                            } else {
                                self.yield_apps.retain(|r| r != raw);
                            }
                        }
                        if self.status.apps.iter().any(|a| a == raw) {
                            ui.label(
                                egui::RichText::new(format!("●  {}", i18n::t("apps.running")))
                                    .color(s.accent2),
                            );
                        } else {
                            ui.label("");
                        }
                        ui.end_row();
                    }
                });

            // custom rules
            let custom: Vec<String> = self
                .yield_apps
                .iter()
                .filter(|r| !config::APP_PRESETS.iter().any(|(_, p)| p == *r))
                .cloned()
                .collect();
            if !custom.is_empty() {
                ui.add_space(10.0);
                ui.label(egui::RichText::new(i18n::t("apps.custom")).strong());
                for raw in custom {
                    let Some(rule) = config::AppRule::parse(&raw) else {
                        continue;
                    };
                    ui.horizontal(|ui| {
                        let devs = if rule.keywords.is_empty() {
                            i18n::t("apps.all").to_string()
                        } else {
                            rule.keywords.join(", ")
                        };
                        let running = self.status.apps.iter().any(|a| *a == raw);
                        ui.label(format!("{}  →  {}", rule.label(), devs));
                        if running {
                            ui.label(
                                egui::RichText::new(format!("●  {}", i18n::t("apps.running")))
                                    .color(s.accent2),
                            );
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if accent_button(ui, i18n::t("apps.remove"), false).clicked() {
                                self.yield_apps.retain(|r| *r != raw);
                            }
                        });
                    });
                }
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_process)
                        .hint_text(i18n::t("apps.process"))
                        .desired_width(220.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_devices)
                        .hint_text(i18n::t("apps.devices"))
                        .desired_width(240.0),
                );
                let valid = !self.new_process.trim().is_empty();
                if ui
                    .add_enabled(
                        valid,
                        egui::Button::new(format!("+  {}", i18n::t("apps.add"))),
                    )
                    .clicked()
                {
                    let process = self.new_process.trim().replace(['=', '|', '"'], "");
                    let devices: Vec<String> = self
                        .new_devices
                        .split([',', '|'])
                        .map(|d| d.trim().replace(['=', '"'], ""))
                        .filter(|d| !d.is_empty())
                        .collect();
                    let raw = if devices.is_empty() {
                        process
                    } else {
                        format!("{process}={}", devices.join("|"))
                    };
                    if !self.yield_apps.contains(&raw) {
                        self.yield_apps.push(raw);
                    }
                    self.new_process.clear();
                    self.new_devices.clear();
                }
            });
        });
        if self.yield_apps != before {
            let list = config::toml_list(&self.yield_apps);
            self.set("", "yield_apps", list);
        }
    }

    fn appearance_page(&mut self, ui: &mut egui::Ui) {
        let s = sk();
        heading(ui, i18n::t("nav.appearance"));
        let before = self.prefs.clone();

        ui.label(egui::RichText::new(i18n::t("ap.skin")).size(15.0).strong());
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(14.0, 14.0);
            for (id, skin) in SKINS {
                let (r, resp) = ui.allocate_exact_size(vec2(170.0, 120.0), Sense::click());
                let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                let selected = self.prefs.skin == id;
                let p = ui.painter();
                p.rect(
                    r,
                    Rounding::same(skin.radius),
                    skin.bg,
                    Stroke::new(
                        if selected { 2.0 } else { 1.0 },
                        if selected { s.accent } else { s.border },
                    ),
                );
                // mini preview: sidebar, cards, accent bar
                let side = Rect::from_min_size(r.min + vec2(8.0, 8.0), vec2(32.0, 72.0));
                p.rect_filled(side, Rounding::same(4.0), skin.sidebar);
                for i in 0..2 {
                    let c = Rect::from_min_size(
                        r.min + vec2(48.0 + i as f32 * 58.0, 8.0),
                        vec2(52.0, 46.0),
                    );
                    p.rect_filled(c, Rounding::same(skin.radius * 0.4), skin.card);
                }
                let bar = Rect::from_min_size(r.min + vec2(48.0, 62.0), vec2(110.0, 6.0));
                gradient_rect(p, bar, skin.accent, skin.accent2);
                p.text(
                    pos2(r.left() + 10.0, r.bottom() - 16.0),
                    Align2::LEFT_CENTER,
                    i18n::t(&format!("skin.{id}")),
                    FontId::proportional(13.0),
                    skin.text,
                );
                if resp.clicked() {
                    self.prefs.skin = id.to_string();
                    self.prefs.accent1 = None;
                    self.prefs.accent2 = None;
                    self.prefs.radius = None;
                }
            }
        });

        ui.add_space(16.0);
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::Grid::new("appearance")
                .num_columns(2)
                .spacing(vec2(24.0, 14.0))
                .show(ui, |ui| {
                    let cur = self.prefs.skin();
                    for (key, field, value) in [
                        ("ap.accent1", 0, cur.accent),
                        ("ap.accent2", 1, cur.accent2),
                    ] {
                        ui.label(muted(i18n::t(key)));
                        let mut arr = [value.r(), value.g(), value.b()];
                        if egui::color_picker::color_edit_button_srgb(ui, &mut arr).changed() {
                            let hex = Rgb::new(arr[0], arr[1], arr[2]).to_hex();
                            if field == 0 {
                                self.prefs.accent1 = Some(hex)
                            } else {
                                self.prefs.accent2 = Some(hex)
                            }
                        }
                        ui.end_row();
                    }
                    ui.label(muted(i18n::t("ap.radius")));
                    let mut r = self.prefs.radius.unwrap_or(cur.radius);
                    if ui
                        .add(egui::Slider::new(&mut r, 0.0..=24.0).show_value(false))
                        .changed()
                    {
                        self.prefs.radius = Some(r);
                    }
                    ui.end_row();
                    ui.label(muted(i18n::t("ap.zoom")));
                    let resp = ui.add(
                        egui::Slider::new(&mut self.zoom_edit, 0.8..=1.5)
                            .custom_formatter(|v, _| format!("{:.0} %", v * 100.0)),
                    );
                    // only apply on release, otherwise the slider jumps while dragging
                    if resp.drag_stopped() || (resp.changed() && !resp.dragged()) {
                        self.prefs.zoom = self.zoom_edit;
                    }
                    ui.end_row();
                    for (key, flag) in [
                        ("ap.compact", &mut self.prefs.compact),
                        ("ap.banner", &mut self.prefs.banner),
                        ("ap.anim", &mut self.prefs.animations),
                        ("ap.splash", &mut self.prefs.splash),
                        ("ap.sound", &mut self.prefs.sound),
                    ] {
                        ui.label(muted(i18n::t(key)));
                        ui.checkbox(flag, "");
                        ui.end_row();
                    }
                });
            ui.add_space(8.0);
            if accent_button(ui, i18n::t("ap.reset"), false).clicked() {
                self.prefs = UiPrefs::default();
                self.zoom_edit = self.prefs.zoom;
            }
        });

        if self.prefs != before {
            apply_style(ui.ctx(), &self.prefs);
            self.prefs_dirty = true;
        }
    }

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        heading(ui, i18n::t("nav.settings"));
        let mut want_all_fonts = false;
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::Grid::new("settings")
                .num_columns(2)
                .spacing(vec2(24.0, 14.0))
                .show(ui, |ui| {
                    ui.label(muted(i18n::t("set.language")));
                    let cur = i18n::current();
                    let mut sel = cur.code.to_string();
                    egui::ComboBox::new("language", "")
                        .selected_text(cur.native)
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            want_all_fonts = true;
                            for l in LANGS {
                                ui.selectable_value(&mut sel, l.code.to_string(), l.native);
                            }
                        });
                    if sel != cur.code {
                        i18n::set(&sel);
                        self.language = sel.clone();
                        self.set("", "language", config::toml_str(&sel));
                    }
                    ui.end_row();
                    ui.label("");
                    ui.label(
                        egui::RichText::new(i18n::t("set.language.desc"))
                            .size(12.0)
                            .color(sk().muted),
                    );
                    ui.end_row();

                    ui.label(muted(i18n::t("set.fps")));
                    let mut fps = self.fps as f32;
                    if ui
                        .add(egui::Slider::new(&mut fps, 10.0..=60.0).suffix(" FPS"))
                        .changed()
                    {
                        self.fps = fps as u32;
                        self.set("", "fps", self.fps.to_string());
                    }
                    ui.end_row();

                    #[cfg(windows)]
                    {
                        ui.label(muted(i18n::t("set.autostart")));
                        let mut on = self.autostart;
                        if ui
                            .checkbox(&mut on, i18n::t("set.autostart.desc"))
                            .changed()
                            && crate::autostart::set(on)
                        {
                            self.autostart = on;
                        }
                        ui.end_row();
                    }
                });
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(i18n::t("set.admin"))
                    .size(12.0)
                    .color(sk().muted),
            );
        });
        if want_all_fonts {
            // language names like 日本語 or 한국어 need their own fonts
            self.fonts.ensure(
                ui.ctx(),
                &[
                    Script::Japanese,
                    Script::ChineseSimplified,
                    Script::ChineseTraditional,
                    Script::Korean,
                ],
            );
        } else {
            self.fonts.ensure(ui.ctx(), &[i18n::current().script]);
        }
    }

    fn bottom_bar(&mut self, ui: &mut egui::Ui, t: f32, grid: &ScreenGrid) {
        let s = sk();
        let full = ui.max_rect();
        let thumb = Rect::from_min_size(
            pos2(full.left() + 16.0, full.center().y - 26.0),
            vec2(52.0, 52.0),
        );
        led_grid(
            ui.painter(),
            thumb,
            &self.effect_of(&self.eff.kind),
            &Ctx {
                t,
                screen: Some(grid),
            },
            6,
            6,
        );
        ui.painter().text(
            pos2(thumb.right() + 14.0, full.center().y - 10.0),
            Align2::LEFT_CENTER,
            self.kind_name(&self.eff.kind),
            FontId::proportional(16.0),
            s.text,
        );
        let sub = if self.theme_in_use() {
            tf(
                "label.theme",
                themes::get(self.eff.theme.as_deref().unwrap_or(themes::DEFAULT_THEME)).name,
            )
        } else {
            i18n::t("label.by").to_string()
        };
        ui.painter().text(
            pos2(thumb.right() + 14.0, full.center().y + 12.0),
            Align2::LEFT_CENTER,
            sub,
            FontId::proportional(12.0),
            s.muted,
        );

        let mid = Rect::from_center_size(full.center(), vec2(320.0, 40.0));
        ui.allocate_ui_at_rect(mid, |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(muted(i18n::t("bar.speed")));
                let mut sp = self.eff.speed.unwrap_or(0.5);
                if ui
                    .add(egui::Slider::new(&mut sp, 0.05..=3.0).show_value(false))
                    .changed()
                {
                    self.eff.speed = Some(sp);
                    self.set("effect", "speed", format!("{sp:.3}"));
                }
            });
        });

        let right = Rect::from_min_max(
            pos2(full.right() - 340.0, full.top()),
            pos2(full.right() - 16.0, full.bottom()),
        );
        ui.allocate_ui_at_rect(right, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let on = self.eff.kind != "off";
                let label = if on {
                    i18n::t("bar.on")
                } else {
                    i18n::t("bar.off")
                };
                if accent_button(ui, label, on).clicked() {
                    if on {
                        let prev = self.eff.kind.clone();
                        self.select_effect("off");
                        self.prev_kind = prev;
                    } else {
                        let k = self.prev_kind.clone();
                        self.select_effect(&k);
                    }
                }
                ui.add_space(10.0);
                let mut b = self.brightness;
                if ui
                    .add(egui::Slider::new(&mut b, 0.0..=1.0).show_value(false))
                    .changed()
                {
                    self.brightness = b;
                    self.set("", "brightness", format!("{b:.2}"));
                }
                ui.label(egui::RichText::new("☀").size(18.0).color(s.muted));
            });
        });
    }

    // Intro
    //
    // 0.15s  a point of light appears
    // 0.30s  rings and sparks pull inward, the orb condenses
    // 1.25s  ignition: flash, shockwave, color glow
    // 1.60s  L U M E N fades in letter by letter
    // 2.45s  detected devices orbit the orb as lights
    // 2.95s  the orb flies to its spot in the sidebar and the UI fades in
    // The startup sound (assets/startup.wav) follows this exact timing.

    fn intro(&self, ctx: &egui::Context, t: f32) {
        let s = sk();
        let p = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("intro"),
        ));
        let r = ctx.screen_rect();
        let c0 = r.center() + vec2(0.0, -34.0);
        let big_r = (r.height() * 0.15).clamp(56.0, 120.0);
        let tau = std::f32::consts::TAU;
        let palette = [rgb(0xc4479a), rgb(0x7a5cd6), rgb(0x3a9e9a), rgb(0x4a63d0)];

        let fly = ease_in_out(phase(t, 2.95, 0.5));
        let fade = 1.0 - fly;
        p.rect_filled(r, Rounding::ZERO, with_alpha(rgb(0x07080d), fade));

        // flight target: the orb in the sidebar
        let target = if self.mark_rect.is_positive() {
            self.mark_rect
        } else {
            Rect::from_center_size(c0, vec2(36.0, 36.0))
        };
        // starts as a small core that blooms into the full orb on ignition
        let grow = 0.22 * ease_out(phase(t, 0.6, 0.6)) + 0.78 * ease_out_back(phase(t, 1.25, 0.5));
        let orb_r = lerp(big_r * grow, target.width() / 2.0, fly);
        let center = c0 + (target.center() - c0) * fly;

        // colored ambient light after ignition
        let ign = phase(t, 1.25, 0.6);
        if ign > 0.0 && fade > 0.0 {
            for (i, col) in palette.iter().enumerate() {
                let ang = t * 0.25 + i as f32 * tau / 4.0;
                let pos = c0 + vec2(ang.cos(), ang.sin()) * big_r * 0.9;
                for k in 0..7 {
                    p.circle_filled(
                        pos,
                        big_r * (1.3 + k as f32 * 0.5),
                        with_alpha(*col, 0.011 * ign * fade),
                    );
                }
            }
        }

        // rings pulling inward
        for i in 0..4 {
            let k = phase(t, 0.30 + i as f32 * 0.12, 0.8);
            if k > 0.0 && k < 1.0 {
                let radius = big_r * (4.6 - 3.6 * k * k);
                let alpha = (k * std::f32::consts::PI).sin() * 0.35;
                p.circle_stroke(
                    c0,
                    radius,
                    Stroke::new(1.3, with_alpha(palette[i % 4], alpha)),
                );
            }
        }

        // sparks spiraling into the center
        for i in 0..42 {
            let fi = i as f32;
            let seed = (fi * 12.9898).sin() * 43758.547;
            let rnd = seed - seed.floor();
            let k = phase(t, 0.30 + (i % 8) as f32 * 0.045, 0.9);
            if k > 0.0 && k < 1.0 {
                let ang = fi * 2.399 + k * 2.4;
                let dist = lerp(big_r * (3.2 + rnd * 1.6), big_r * 0.85, k * k);
                let pos = c0 + vec2(ang.cos(), ang.sin()) * dist;
                let alpha = (k * std::f32::consts::PI).sin();
                p.circle_filled(
                    pos,
                    1.2 + rnd * 2.0,
                    with_alpha(lerp32(palette[i % 4], Color32::WHITE, 0.5), alpha),
                );
            }
        }

        // point of light before ignition
        let appear = phase(t, 0.15, 0.25);
        if t < 1.4 {
            let breath = 1.0 + 0.25 * (t * 9.0).sin();
            let a = appear * (1.0 - phase(t, 1.2, 0.2));
            for k in 0..5 {
                p.circle_filled(
                    c0,
                    (3.0 + k as f32 * 5.0) * breath,
                    with_alpha(rgb(0xd9c8ff), a * 0.18 / (k as f32 + 1.0)),
                );
            }
            p.circle_filled(c0, 2.5 * breath, with_alpha(Color32::WHITE, a));
        }

        // glow behind the orb, then the orb itself
        if orb_r > 0.5 {
            let glow = grow.min(1.0) * (0.6 + 0.4 * ign);
            for k in 0..9 {
                let col = palette[(k + (t * 2.0) as usize) % 4];
                p.circle_filled(
                    center,
                    orb_r * (1.04 + k as f32 * 0.085),
                    with_alpha(col, 0.045 * glow * (1.0 - k as f32 / 9.0) * fade.max(0.25)),
                );
            }
            image(
                &p,
                &self.orb,
                Rect::from_center_size(center, vec2(orb_r * 2.0, orb_r * 2.0)),
                Color32::WHITE,
            );
        }

        // ignition: flash and shockwave
        // soft flash from stacked translucent circles
        let fl = phase(t, 1.25, 0.35);
        if fl > 0.0 && fl < 1.0 {
            for k in 0..6 {
                let rr = big_r * (0.4 + fl * 0.9 + k as f32 * 0.22);
                p.circle_filled(
                    c0,
                    rr,
                    with_alpha(rgb(0xf3ecff), 0.10 * (1.0 - fl) * (1.0 - k as f32 / 6.0)),
                );
            }
        }
        let sw = phase(t, 1.25, 0.95);
        if sw > 0.0 && sw < 1.0 {
            let radius = big_r * (1.0 + ease_out(sw) * 5.5);
            p.circle_stroke(
                c0,
                radius,
                Stroke::new(
                    2.5 * (1.0 - sw) + 0.4,
                    with_alpha(rgb(0xe8dcff), 0.55 * (1.0 - sw)),
                ),
            );
            p.circle_stroke(
                c0,
                radius * 0.82,
                Stroke::new(1.0, with_alpha(palette[2], 0.3 * (1.0 - sw))),
            );
        }

        // L U M E N
        let size = 36.0;
        let font = FontId::proportional(size);
        let tracking = size * 0.62;
        let letters = ['L', 'U', 'M', 'E', 'N'];
        let widths: Vec<f32> = letters
            .iter()
            .map(|ch| {
                p.layout_no_wrap(ch.to_string(), font.clone(), Color32::WHITE)
                    .size()
                    .x
            })
            .collect();
        let total: f32 = widths.iter().sum::<f32>() + tracking * 4.0;
        let mut x = c0.x - total / 2.0;
        let y = c0.y + big_r + 62.0;
        for (i, ch) in letters.iter().enumerate() {
            let k = ease_out(phase(t, 1.60 + i as f32 * 0.18, 0.4));
            if k > 0.0 {
                let spread = (1.0 - k) * (i as f32 - 2.0) * 14.0;
                let pos = pos2(x + spread, y + (1.0 - k) * 12.0);
                let col = with_alpha(rgb(0xe6e8f0), k * fade);
                let glow_col = with_alpha(palette[i % 4], 0.35 * k * fade);
                p.text(
                    pos + vec2(0.0, 1.0),
                    Align2::LEFT_CENTER,
                    ch,
                    font.clone(),
                    glow_col,
                );
                p.text(pos, Align2::LEFT_CENTER, ch, font.clone(), col);
            }
            x += widths[i] + tracking;
        }

        // devices as orbiting lights
        let n = self.status.devices.len();
        let shown = n.min(16);
        for j in 0..shown {
            let k = phase(t, 2.45 + j as f32 * 0.06, 0.3);
            if k > 0.0 {
                let ang = j as f32 / shown as f32 * tau + t * 0.9;
                let pos = center + vec2(ang.cos(), ang.sin()) * orb_r * (1.25 + 0.2 * k);
                p.circle_filled(
                    pos,
                    3.5 * k,
                    with_alpha(lerp32(palette[j % 4], Color32::WHITE, 0.35), k * fade),
                );
            }
        }
        let sub_k = phase(t, 2.5, 0.3) * fade;
        if sub_k > 0.0 {
            let text = if n > 0 {
                tf("intro.devices", n)
            } else {
                i18n::t("intro.ready").to_string()
            };
            p.text(
                pos2(c0.x, y + 38.0),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(14.0),
                with_alpha(rgb(0x8f97ad), sub_k),
            );
        }
        let _ = s;
    }
}

const INTRO_SECS: f64 = 3.45;

fn phase(t: f32, start: f32, len: f32) -> f32 {
    ((t - start) / len).clamp(0.0, 1.0)
}

fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

fn ease_out(x: f32) -> f32 {
    1.0 - (1.0 - x).powi(3)
}

fn ease_in_out(x: f32) -> f32 {
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        1.0 - (-2.0 * x + 2.0).powi(3) / 2.0
    }
}

/// Slight overshoot so the orb "lands".
fn ease_out_back(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (x - 1.0).powi(3) + c1 * (x - 1.0).powi(2)
}

/// Plays the startup sound. A custom `startup.wav` next to lumen.exe takes priority.
fn play_startup_sound() {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::HMODULE;
        use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
        let custom = std::env::current_exe()
            .ok()
            .map(|e| e.with_file_name("startup.wav"))
            .and_then(|p| std::fs::read(p).ok())
            .filter(|d| d.len() > 44 && &d[0..4] == b"RIFF");
        // the data has to stay valid while it's playing
        let data: &'static [u8] = match custom {
            Some(d) => Box::leak(d.into_boxed_slice()),
            None => crate::assets::STARTUP_WAV,
        };
        unsafe {
            let _ = PlaySoundW(
                PCWSTR(data.as_ptr() as *const u16),
                HMODULE::default(),
                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
            );
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = ctx.input(|i| i.time);
        let t = now as f32;
        let intro = if self.prefs.splash { INTRO_SECS } else { 0.0 };
        self.intro_active = now < intro;
        let animate = self.prefs.animations || self.intro_active;
        ctx.request_repaint_after(Duration::from_millis(if self.intro_active {
            16
        } else if animate {
            33
        } else {
            500
        }));

        if now - self.last_status_read > 1.0 {
            self.last_status_read = now;
            self.status = read_status();
            // close the window once the service was stopped via "Quit lumen"
            let alive = crate::procs::service_alive();
            if alive {
                self.service_seen = true;
            } else if self.service_seen {
                self.flush(now, true);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        let pt = self.preview_t(t);
        let grid = fake_screen(pt);
        let s = sk();

        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(if self.prefs.compact { 72.0 } else { 220.0 })
            .frame(
                egui::Frame::none()
                    .fill(s.sidebar)
                    .inner_margin(Margin::same(14.0)),
            )
            .show(ctx, |ui| self.nav(ui, t));

        egui::TopBottomPanel::bottom("bar")
            .exact_height(78.0)
            .frame(
                egui::Frame::none()
                    .fill(s.sidebar)
                    .stroke(Stroke::new(1.0, s.border)),
            )
            .show(ctx, |ui| self.bottom_bar(ui, pt, &grid));

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(s.bg))
            .show(ctx, |ui| {
                if self.prefs.banner {
                    self.banner(ui);
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::none()
                            .inner_margin(Margin::symmetric(26.0, 14.0))
                            .show(ui, |ui| {
                                match self.page {
                                    Page::Home => self.home(ui, pt, &grid),
                                    Page::Effects => self.effects_page(ui, pt, &grid),
                                    Page::Themes => self.themes_page(ui, pt),
                                    Page::Studio => self.studio_page(ui, pt, &grid),
                                    Page::Devices => self.devices_page(ui, pt, &grid),
                                    Page::Appearance => self.appearance_page(ui),
                                    Page::Settings => self.settings_page(ui),
                                }
                                ui.add_space(30.0);
                            });
                    });
            });

        if self.intro_active {
            self.intro(ctx, t);
        }

        self.flush(now, false);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.flush(f64::MAX, true);
    }
}

pub fn run() -> anyhow::Result<()> {
    let icon = egui::IconData {
        rgba: crate::assets::ICON256.to_vec(),
        width: 256,
        height: 256,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("lumen")
            .with_icon(std::sync::Arc::new(icon))
            .with_inner_size([1240.0, 800.0])
            .with_min_inner_size([980.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native("lumen", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
        .map_err(|e| anyhow::anyhow!("couldn't open the window: {e}"))
}
