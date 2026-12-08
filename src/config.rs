//! Config from lumen.toml (next to the exe).
//! The file is reloaded while running whenever it changes.
//! Custom effects from the LED Studio live in lumen-creations.toml.

use crate::effects::{Blend, Effect, Layer, Rgb};
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const DEFAULT_CONFIG: &str = r##"# lumen config
# Pretty much everything can be set from the lumen window.
# Changes to this file are picked up automatically when you save it.

language = "auto"   # "auto" = Windows language, otherwise e.g. "de", "en", "ja", "zh-CN"
fps = 30            # frame rate for animated effects (15-60 makes sense)
brightness = 0.8    # 0.0 - 1.0

# Devices lumen should leave alone (part of the device name is enough).
# The OpenRGB instance started by lumen leaves them alone too.
exclude = []

# Other RGB apps: while one of them is running, lumen releases the matching devices.
# Format: "process=device" (several separated by |), without "=device" all devices are released.
yield_apps = ["ngenuity=hyperx", "icue=corsair", "razer synapse|razerappengine=razer", "lghub=logitech", "steelseriesgg|steelseriesengine=steelseries", "armourycrate=asus|aura|rog", "msi.centralserver|mysticlight=msi", "nzxt cam=nzxt", "rgbfusion=gigabyte|fusion", "signalrgb"]

[effect]
# Types: off, static, breathing, spectrum, rainbow_wave, gradient,
#        stripes, theme_wave, twinkle, comet, ambience, custom:<id> (LED Studio)
type = "stripes"
color = "#2b2bff"   # base color (static, breathing, stripes, comet)
theme = "neon_tokyo" # color theme (theme_wave, twinkle; also stripes/comet with use_theme)
use_theme = false   # true = theme colors instead of the base color
from = "#00e5ff"    # for gradient
to = "#ff4fd8"      # for gradient
speed = 0.5         # speed
width = 1.0         # wavelength (rainbow_wave, theme_wave)
bands = 3.0         # number of stripes (stripes)
duty = 0.5          # "on" share per stripe, 0.5 = half on, half off
softness = 0.3      # soft stripe edges (0 = hard)
density = 0.25      # how many LEDs twinkle at once (twinkle)
tail = 0.35         # tail length (comet)
saturation = 0.6    # color boost (ambience)

[gigabyte]
# LED count on the ARGB headers (3-pin, 5V). 0 = nothing connected.
# ARGB strips don't report their length, so the default is generous.
d_led1 = 120
d_led2 = 120
# "auto" reads the color order from the controller. Wrong colors? Set it to e.g. "GRB"
argb_order = "auto"

[openrgb]
# Control everything OpenRGB knows (ASUS, MSI, Corsair, Razer, RAM, GPUs ...)
# through the OpenRGB SDK server. If OpenRGB isn't running, nothing happens.
enabled = true
port = 6742
# Start OpenRGB hidden in the background if it's installed
autostart = true
# Optional: path to OpenRGB.exe if it lives somewhere else
# path = "C:\\Tools\\OpenRGB\\OpenRGB.exe"

# Optional: different effects for single devices.
# "match" is compared against the device name (case insensitive, substring is enough).
# [[device]]
# match = "D_LED1"
# type = "static"
# color = "#ffffff"
"##;

#[derive(Debug, Deserialize, Serialize, Clone, Default, PartialEq)]
pub struct EffectCfg {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub use_theme: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bands: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duty: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub softness: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub density: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tail: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saturation: Option<f32>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct DeviceCfg {
    #[serde(rename = "match")]
    pub pattern: String,
    #[serde(flatten)]
    pub effect: EffectCfg,
}

#[derive(Debug, Deserialize, Clone, PartialEq)]
pub struct GigabyteCfg {
    #[serde(default = "default_leds")]
    pub d_led1: usize,
    #[serde(default = "default_leds")]
    pub d_led2: usize,
    #[serde(default = "default_order")]
    pub argb_order: String,
}

fn default_order() -> String {
    "auto".into()
}

fn default_leds() -> usize {
    120
}

impl Default for GigabyteCfg {
    fn default() -> Self {
        GigabyteCfg {
            d_led1: default_leds(),
            d_led2: default_leds(),
            argb_order: default_order(),
        }
    }
}

#[derive(Debug, Deserialize, Clone, PartialEq)]
pub struct OpenRgbCfg {
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default = "yes")]
    pub autostart: bool,
    pub path: Option<String>,
}

fn yes() -> bool {
    true
}

fn default_port() -> u16 {
    6742
}

impl Default for OpenRgbCfg {
    fn default() -> Self {
        OpenRgbCfg {
            enabled: true,
            port: default_port(),
            autostart: true,
            path: None,
        }
    }
}

// LED Studio (custom effects)

#[derive(Debug, Deserialize, Serialize, Clone, PartialEq)]
pub struct LayerCfg {
    #[serde(flatten)]
    pub effect: EffectCfg,
    #[serde(default = "default_blend")]
    pub blend: String,
    #[serde(default = "one")]
    pub opacity: f32,
    #[serde(default)]
    pub start: f32,
    #[serde(default = "one")]
    pub end: f32,
    #[serde(default)]
    pub reverse: bool,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn default_blend() -> String {
    "lighten".into()
}

fn one() -> f32 {
    1.0
}

impl LayerCfg {
    pub fn new(kind: &str) -> LayerCfg {
        let mut effect = parse(DEFAULT_CONFIG)
            .map(|c| c.effect_raw)
            .unwrap_or_default();
        effect.kind = kind.to_string();
        LayerCfg {
            effect,
            blend: default_blend(),
            opacity: 1.0,
            start: 0.0,
            end: 1.0,
            reverse: false,
            enabled: true,
        }
    }
}

#[derive(Debug, Deserialize, Serialize, Clone, PartialEq)]
pub struct Creation {
    pub id: u64,
    pub name: String,
    #[serde(default, rename = "layer")]
    pub layers: Vec<LayerCfg>,
}

impl Creation {
    pub fn kind(&self) -> String {
        format!("custom:{}", self.id)
    }
}

#[derive(Debug, Deserialize, Serialize, Default)]
struct CreationsFile {
    #[serde(default, rename = "creation")]
    creations: Vec<Creation>,
}

pub fn creations_path(config: &Path) -> PathBuf {
    config.with_file_name("lumen-creations.toml")
}

pub fn load_creations(config: &Path) -> Vec<Creation> {
    std::fs::read_to_string(creations_path(config))
        .ok()
        .and_then(|t| toml::from_str::<CreationsFile>(&t).ok())
        .map(|f| f.creations)
        .unwrap_or_default()
}

pub fn save_creations(config: &Path, creations: &[Creation]) -> Result<()> {
    let file = CreationsFile {
        creations: creations.to_vec(),
    };
    let text = format!(
        "# lumen - custom effects from the LED Studio (written by the app)\n\n{}",
        toml::to_string_pretty(&file)?
    );
    std::fs::write(creations_path(config), text)?;
    Ok(())
}

// Full config

// Other RGB apps

/// Known vendor apps: (display name, rule)
pub const APP_PRESETS: &[(&str, &str)] = &[
    ("HyperX NGENUITY", "ngenuity=hyperx"),
    ("Corsair iCUE", "icue=corsair"),
    ("Razer Synapse", "razer synapse|razerappengine=razer"),
    ("Logitech G HUB", "lghub=logitech"),
    (
        "SteelSeries GG",
        "steelseriesgg|steelseriesengine=steelseries",
    ),
    ("ASUS Armoury Crate", "armourycrate=asus|aura|rog"),
    ("MSI Center", "msi.centralserver|mysticlight=msi"),
    ("NZXT CAM", "nzxt cam=nzxt"),
    ("Gigabyte RGB Fusion", "rgbfusion=gigabyte|fusion"),
    ("SignalRGB", "signalrgb"),
];

fn default_apps() -> Vec<String> {
    APP_PRESETS.iter().map(|(_, r)| r.to_string()).collect()
}

/// If one of the processes is running, devices with one of the keywords in their
/// name are released (no keywords = all devices).
#[derive(Debug, Clone, PartialEq)]
pub struct AppRule {
    pub raw: String,
    pub processes: Vec<String>,
    pub keywords: Vec<String>,
}

impl AppRule {
    pub fn parse(raw: &str) -> Option<AppRule> {
        let (procs, kws) = raw.split_once('=').unwrap_or((raw, ""));
        let split = |s: &str| -> Vec<String> {
            s.split('|')
                .map(|p| p.trim().to_lowercase().trim_end_matches(".exe").to_string())
                .filter(|p| !p.is_empty())
                .collect()
        };
        let processes = split(procs);
        (!processes.is_empty()).then(|| AppRule {
            raw: raw.to_string(),
            processes,
            keywords: split(kws),
        })
    }

    /// Is one of the apps running? `running` holds lowercase process names.
    pub fn is_running(&self, running: &[String]) -> bool {
        running
            .iter()
            .any(|r| self.processes.iter().any(|p| r.contains(p.as_str())))
    }

    pub fn covers(&self, device_name: &str) -> bool {
        let n = device_name.to_lowercase();
        self.keywords.is_empty() || self.keywords.iter().any(|k| n.contains(k.as_str()))
    }

    /// Display name: the known app's name, or the rule itself
    pub fn label(&self) -> String {
        APP_PRESETS
            .iter()
            .find(|(_, r)| *r == self.raw)
            .map(|(n, _)| n.to_string())
            .unwrap_or_else(|| self.processes.join(" / "))
    }
}

/// Should lumen leave this device alone entirely?
pub fn is_excluded(exclude: &[String], device_name: &str) -> bool {
    let n = device_name.to_lowercase();
    exclude.iter().any(|e| {
        let e = e.trim().to_lowercase();
        !e.is_empty() && n.contains(&e)
    })
}

/// TOML string array, e.g. ["a", "b"]
pub fn toml_list(items: &[String]) -> String {
    format!(
        "[{}]",
        items
            .iter()
            .map(|s| toml_str(s))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

#[derive(Debug, Deserialize)]
struct RawConfig {
    language: Option<String>,
    #[serde(default)]
    exclude: Vec<String>,
    #[serde(default = "default_apps")]
    yield_apps: Vec<String>,
    fps: Option<u32>,
    rescan: Option<u64>,
    brightness: Option<f32>,
    effect: EffectCfg,
    #[serde(default)]
    gigabyte: GigabyteCfg,
    #[serde(default)]
    openrgb: OpenRgbCfg,
    #[serde(default)]
    device: Vec<DeviceCfg>,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub language: String,
    /// Devices lumen never touches (substrings of device names)
    pub exclude: Vec<String>,
    /// Other RGB apps lumen hands devices over to
    pub yield_apps: Vec<AppRule>,
    pub fps: u32,
    pub brightness: f32,
    pub effect: Effect,
    /// Effect type as text, e.g. "rainbow_wave" or "custom:17330..."
    pub effect_kind: String,
    /// Raw values from [effect] so the UI can show them
    pub effect_raw: EffectCfg,
    /// Bumped by the UI to trigger a new device scan
    pub rescan: u64,
    pub gigabyte: GigabyteCfg,
    pub openrgb: OpenRgbCfg,
    pub overrides: Vec<(String, Effect)>,
}

impl Config {
    pub fn effect_for(&self, device_name: &str) -> &Effect {
        let lower = device_name.to_lowercase();
        self.overrides
            .iter()
            .find(|(p, _)| lower.contains(p.as_str()))
            .map(|(_, e)| e)
            .unwrap_or(&self.effect)
    }
}

fn color(field: &Option<String>, name: &str, fallback: Rgb) -> Result<Rgb> {
    match field {
        None => Ok(fallback),
        Some(s) => Rgb::from_hex(s).ok_or_else(|| anyhow!("'{name}' is not a valid color: {s}")),
    }
}

fn build_effect(c: &EffectCfg, creations: &[Creation]) -> Result<Effect> {
    let white = Rgb::new(255, 255, 255);
    let speed = c.speed.unwrap_or(0.5);
    let theme_colors = || {
        crate::themes::get(c.theme.as_deref().unwrap_or(crate::themes::DEFAULT_THEME))
            .colors
            .to_vec()
    };
    let main_colors = |fallback: Rgb| -> Result<Vec<Rgb>> {
        if c.use_theme.unwrap_or(false) {
            Ok(theme_colors())
        } else {
            Ok(vec![color(&c.color, "color", fallback)?])
        }
    };
    let kind = c.kind.to_lowercase();
    if let Some(id) = kind.strip_prefix("custom:") {
        let id: u64 = id.trim().parse().unwrap_or(0);
        let Some(cr) = creations.iter().find(|cr| cr.id == id) else {
            return Ok(Effect::Off);
        };
        let layers = cr
            .layers
            .iter()
            .filter(|l| l.enabled && !l.effect.kind.starts_with("custom:"))
            .map(|l| {
                Ok(Layer {
                    effect: build_effect(&l.effect, &[])?,
                    blend: Blend::from_id(&l.blend),
                    opacity: l.opacity,
                    start: l.start,
                    end: l.end,
                    reverse: l.reverse,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        return Ok(Effect::Layers(layers));
    }
    Ok(match kind.as_str() {
        "stripes" => Effect::Stripes {
            colors: main_colors(Rgb::new(0x2b, 0x2b, 0xff))?,
            bands: c.bands.unwrap_or(3.0).clamp(0.2, 40.0),
            duty: c.duty.unwrap_or(0.5),
            softness: c.softness.unwrap_or(0.3),
            speed,
        },
        "theme_wave" => Effect::ThemeWave {
            colors: theme_colors(),
            speed,
            width: c.width.unwrap_or(1.0),
        },
        "twinkle" => Effect::Twinkle {
            colors: theme_colors(),
            speed,
            density: c.density.unwrap_or(0.25),
        },
        "comet" => Effect::Comet {
            colors: main_colors(white)?,
            speed,
            tail: c.tail.unwrap_or(0.35),
        },
        "ambience" => Effect::Ambience {
            saturation: c.saturation.unwrap_or(0.6),
        },
        "off" => Effect::Off,
        "static" => Effect::Static {
            color: color(&c.color, "color", white)?,
        },
        "breathing" => Effect::Breathing {
            color: color(&c.color, "color", white)?,
            speed,
        },
        "spectrum" => Effect::Spectrum { speed },
        "rainbow_wave" | "wave" => Effect::RainbowWave {
            speed,
            width: c.width.unwrap_or(1.0),
        },
        "gradient" => Effect::Gradient {
            from: color(&c.from, "from", white)?,
            to: color(&c.to, "to", white)?,
        },
        other => return Err(anyhow!("Unbekannter Effekt-Typ: {other}")),
    })
}

pub fn parse_with(text: &str, creations: &[Creation]) -> Result<Config> {
    let raw: RawConfig = toml::from_str(text).context("couldn't read lumen.toml")?;
    let mut overrides = Vec::new();
    for d in &raw.device {
        overrides.push((
            d.pattern.to_lowercase(),
            build_effect(&d.effect, creations)?,
        ));
    }
    Ok(Config {
        language: raw.language.unwrap_or_else(|| "auto".into()),
        exclude: raw
            .exclude
            .into_iter()
            .filter(|e| !e.trim().is_empty())
            .collect(),
        yield_apps: raw
            .yield_apps
            .iter()
            .filter_map(|r| AppRule::parse(r))
            .collect(),
        fps: raw.fps.unwrap_or(30).clamp(1, 144),
        brightness: raw.brightness.unwrap_or(1.0).clamp(0.0, 1.0),
        effect: build_effect(&raw.effect, creations)?,
        effect_kind: raw.effect.kind.to_lowercase(),
        effect_raw: raw.effect.clone(),
        rescan: raw.rescan.unwrap_or(0),
        gigabyte: raw.gigabyte,
        openrgb: raw.openrgb,
        overrides,
    })
}

pub fn parse(text: &str) -> Result<Config> {
    parse_with(text, &[])
}

/// Loads lumen.toml plus custom effects from lumen-creations.toml.
pub fn load(path: &Path) -> Result<Config> {
    parse_with(&std::fs::read_to_string(path)?, &load_creations(path))
}

/// Path to lumen.toml next to the exe. Creates the file on first start.
pub fn config_path() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let path = exe.with_file_name("lumen.toml");
    if !path.exists() {
        std::fs::write(&path, DEFAULT_CONFIG)?;
    }
    Ok(path)
}

pub fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Replaces `key = ...` in a section ("" = top level) and leaves the rest of the
/// file, comments included, untouched. Adds the key if it's missing.
/// `value` has to be valid TOML already, e.g. "\"static\"" or "0.5".
pub fn set_value_in(text: &str, section: &str, key: &str, value: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut done = false;
    let mut section_seen = section.is_empty();
    let mut insert_at: Option<usize> = None;

    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            if !done && current == section && section_seen && insert_at.is_none() {
                insert_at = Some(out.len());
            }
            current = t.trim_matches(|c| c == '[' || c == ']').trim().to_string();
            if current == section {
                section_seen = true;
            }
        } else if !done && current == section {
            let is_key = t
                .strip_prefix(key)
                .map(|rest| rest.trim_start().starts_with('='))
                .unwrap_or(false);
            if is_key {
                // keep trailing comments
                let comment = line.find(" #").map(|i| &line[i..]).unwrap_or("");
                let pad = if comment.is_empty() { "" } else { "  " };
                out.push(format!("{key} = {value}{pad}{}", comment.trim_start()));
                done = true;
                continue;
            }
        }
        out.push(line.to_string());
    }

    if !done {
        let new_line = format!("{key} = {value}");
        match insert_at {
            Some(i) => out.insert(i, new_line),
            None if current == section && section_seen => out.push(new_line),
            None if section.is_empty() => out.insert(0, new_line),
            None => {
                out.push(format!("\n[{section}]"));
                out.push(new_line);
            }
        }
    }
    let mut s = out.join("\n");
    s.push('\n');
    s
}

pub fn set_value(path: &Path, section: &str, key: &str, value: &str) -> Result<()> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| DEFAULT_CONFIG.to_string());
    std::fs::write(path, set_value_in(&text, section, key, value))?;
    Ok(())
}

/// TOML string with escaping (for names etc.).
pub fn toml_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

// Effect catalog (used by the UI and the tray)

/// Which settings an effect uses (decides which sliders the UI shows).
#[derive(Clone, Copy, Default)]
pub struct Uses {
    pub color: bool,
    pub theme: bool,
    pub theme_optional: bool,
    pub speed: bool,
    pub width: bool,
    pub stripes: bool,
    pub density: bool,
    pub tail: bool,
    pub gradient: bool,
    pub saturation: bool,
}

pub struct EffectInfo {
    pub id: &'static str,
    /// i18n key of the category, e.g. "cat.waves"
    pub category: &'static str,
    pub uses: Uses,
}

impl EffectInfo {
    pub fn name(&self) -> &'static str {
        crate::i18n::t(&format!("eff.{}.name", self.id))
    }
    pub fn desc(&self) -> &'static str {
        crate::i18n::t(&format!("eff.{}.desc", self.id))
    }
}

const U: Uses = Uses {
    color: false,
    theme: false,
    theme_optional: false,
    speed: false,
    width: false,
    stripes: false,
    density: false,
    tail: false,
    gradient: false,
    saturation: false,
};

pub const EFFECTS: &[EffectInfo] = &[
    EffectInfo {
        id: "stripes",
        category: "cat.waves",
        uses: Uses {
            color: true,
            theme_optional: true,
            speed: true,
            stripes: true,
            ..U
        },
    },
    EffectInfo {
        id: "theme_wave",
        category: "cat.waves",
        uses: Uses {
            theme: true,
            speed: true,
            width: true,
            ..U
        },
    },
    EffectInfo {
        id: "rainbow_wave",
        category: "cat.waves",
        uses: Uses {
            speed: true,
            width: true,
            ..U
        },
    },
    EffectInfo {
        id: "comet",
        category: "cat.waves",
        uses: Uses {
            color: true,
            theme_optional: true,
            speed: true,
            tail: true,
            ..U
        },
    },
    EffectInfo {
        id: "ambience",
        category: "cat.ambient",
        uses: Uses {
            saturation: true,
            ..U
        },
    },
    EffectInfo {
        id: "twinkle",
        category: "cat.ambient",
        uses: Uses {
            theme: true,
            speed: true,
            density: true,
            ..U
        },
    },
    EffectInfo {
        id: "breathing",
        category: "cat.classic",
        uses: Uses {
            color: true,
            speed: true,
            ..U
        },
    },
    EffectInfo {
        id: "spectrum",
        category: "cat.classic",
        uses: Uses { speed: true, ..U },
    },
    EffectInfo {
        id: "gradient",
        category: "cat.classic",
        uses: Uses {
            gradient: true,
            ..U
        },
    },
    EffectInfo {
        id: "static",
        category: "cat.classic",
        uses: Uses { color: true, ..U },
    },
    EffectInfo {
        id: "off",
        category: "cat.classic",
        uses: U,
    },
];

pub fn effect_info(id: &str) -> Option<&'static EffectInfo> {
    EFFECTS.iter().find(|e| e.id == id)
}

/// Builds an effect from raw values (the UI uses this for previews).
pub fn effect_from(c: &EffectCfg, creations: &[Creation]) -> Effect {
    build_effect(c, creations).unwrap_or(Effect::Off)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_parses() {
        let c = parse(DEFAULT_CONFIG).unwrap();
        assert_eq!(c.fps, 30);
        assert_eq!(c.language, "auto");
        assert_eq!(c.effect_kind, "stripes");
        assert_eq!(c.gigabyte.argb_order, "auto");
        assert_eq!(c.gigabyte.d_led1, 120);
        assert!(c.openrgb.enabled);
        assert!(matches!(c.effect, Effect::Stripes { .. }));
    }

    #[test]
    fn device_override() {
        let c = parse(
            r##"
            [effect]
            type = "spectrum"
            [[device]]
            match = "Keyboard"
            type = "static"
            color = "#ffffff"
            "##,
        )
        .unwrap();
        assert!(matches!(
            c.effect_for("Razer Keyboard X"),
            Effect::Static { .. }
        ));
        assert!(matches!(c.effect_for("Mouse"), Effect::Spectrum { .. }));
    }

    #[test]
    fn set_value_keeps_rest() {
        let t = set_value_in(DEFAULT_CONFIG, "effect", "type", "\"static\"");
        let c = parse(&t).unwrap();
        assert_eq!(c.effect_kind, "static");
        assert!(t.contains("# lumen – Konfiguration"));
        let t = set_value_in(&t, "", "brightness", "0.25");
        assert_eq!(parse(&t).unwrap().brightness, 0.25);
        let t = set_value_in(&t, "gigabyte", "d_led1", "24");
        let c = parse(&t).unwrap();
        assert_eq!(c.gigabyte.d_led1, 24);
        assert_eq!(c.effect_kind, "static");
        let t = set_value_in(&t, "", "language", "\"ja\"");
        assert_eq!(parse(&t).unwrap().language, "ja");
    }

    #[test]
    fn exclude_and_app_rules() {
        let c = parse(DEFAULT_CONFIG).unwrap();
        assert!(c.exclude.is_empty());
        assert_eq!(c.yield_apps.len(), APP_PRESETS.len());
        let ngen = &c.yield_apps[0];
        assert_eq!(ngen.label(), "HyperX NGENUITY");
        assert!(ngen.is_running(&["ngenuity2.exe".into()]));
        assert!(!ngen.is_running(&["explorer.exe".into()]));
        assert!(ngen.covers("HyperX Quadcast S"));
        assert!(!ngen.covers("Corsair Vengeance Pro RGB"));
        let signal = c.yield_apps.last().unwrap();
        assert!(signal.covers("some device"));
        let razer = AppRule::parse("razer synapse|razerappengine=razer").unwrap();
        assert!(razer.is_running(&["razerappengine.exe".into()]));

        let t = set_value_in(
            DEFAULT_CONFIG,
            "",
            "exclude",
            &toml_list(&["HyperX Quadcast S".into()]),
        );
        let c = parse(&t).unwrap();
        assert!(is_excluded(&c.exclude, "HyperX QuadCast S"));
        assert!(!is_excluded(&c.exclude, "Logitech G502"));

        // older configs without yield_apps get the default apps
        let old = parse("[effect]\ntype = \"off\"\n").unwrap();
        assert_eq!(old.yield_apps.len(), APP_PRESETS.len());
    }

    #[test]
    fn creations_roundtrip_and_build() {
        let mut a = LayerCfg::new("stripes");
        a.blend = "normal".into();
        let mut b = LayerCfg::new("comet");
        b.start = 0.5;
        b.reverse = true;
        let cr = Creation {
            id: 42,
            name: "Test \"Quote\"".into(),
            layers: vec![a, b],
        };
        let text = toml::to_string_pretty(&CreationsFile {
            creations: vec![cr.clone()],
        })
        .unwrap();
        let back: CreationsFile = toml::from_str(&text).unwrap();
        assert_eq!(back.creations, vec![cr.clone()]);

        let cfg = parse_with(
            &set_value_in(DEFAULT_CONFIG, "effect", "type", &toml_str(&cr.kind())),
            &back.creations,
        )
        .unwrap();
        match cfg.effect {
            Effect::Layers(l) => {
                assert_eq!(l.len(), 2);
                assert_eq!(l[1].blend, Blend::Lighten);
                assert!(l[1].reverse);
            }
            other => panic!("erwartet Layers, bekam {other:?}"),
        }
    }
}
