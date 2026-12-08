//! Tray icon and its context menu. Runs on the main thread (Windows message loop),
//! the effect engine has its own thread.
//! Menu actions write to lumen.toml and the engine picks them up right away.

use crate::i18n::t;
use crate::{autostart, config, log};
use anyhow::Result;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;
use tray_icon::menu::{
    CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, SetTimer, TranslateMessage, MSG,
};

const EFFECTS: [&str; 11] = [
    "stripes",
    "theme_wave",
    "ambience",
    "twinkle",
    "comet",
    "rainbow_wave",
    "spectrum",
    "breathing",
    "gradient",
    "static",
    "off",
];
const BRIGHTNESS: [f32; 4] = [0.25, 0.5, 0.75, 1.0];
const SPEEDS: [(f32, &str); 3] = [
    (0.25, "speed.slow"),
    (0.5, "speed.normal"),
    (1.0, "speed.fast"),
];
const COLORS: [(&str, &str); 9] = [
    ("#ff4fd8", "color.pink"),
    ("#ffffff", "color.white"),
    ("#ff0000", "color.red"),
    ("#ff6a00", "color.orange"),
    ("#ffd000", "color.yellow"),
    ("#00ff40", "color.green"),
    ("#00e5ff", "color.cyan"),
    ("#0040ff", "color.blue"),
    ("#8a2be2", "color.purple"),
];

fn icon() -> Result<Icon> {
    Ok(Icon::from_rgba(crate::assets::ICON32.to_vec(), 32, 32)?)
}

/// Opens the lumen window as a separate process. It closes itself once the
/// service exits.
pub fn open_ui() {
    if let Ok(exe) = std::env::current_exe() {
        if let Err(e) = Command::new(exe).arg("--ui").spawn() {
            log!("couldn't open the window: {e}");
        }
    }
}

/// All menu items, kept around so they can be relabeled when the language changes.
struct Menus {
    open: MenuItem,
    effect_menu: Submenu,
    effects: Vec<(CheckMenuItem, &'static str)>,
    color_menu: Submenu,
    colors: Vec<(MenuItem, &'static str, &'static str)>,
    bright_menu: Submenu,
    brightness: Vec<(CheckMenuItem, f32)>,
    speed_menu: Submenu,
    speeds: Vec<(CheckMenuItem, f32, &'static str)>,
    autostart: CheckMenuItem,
    config: MenuItem,
    log: MenuItem,
    admin: Option<MenuItem>,
    quit: MenuItem,
}

impl Menus {
    fn relabel(&self, tray: &TrayIcon) {
        self.open.set_text(t("tray.open"));
        self.effect_menu.set_text(t("tray.effect"));
        for (item, id) in &self.effects {
            item.set_text(t(&format!("eff.{id}.name")));
        }
        self.color_menu.set_text(t("tray.color"));
        for (item, _, key) in &self.colors {
            item.set_text(t(key));
        }
        self.bright_menu.set_text(t("tray.brightness"));
        self.speed_menu.set_text(t("tray.speed"));
        for (item, _, key) in &self.speeds {
            item.set_text(t(key));
        }
        self.autostart.set_text(t("tray.autostart"));
        self.config.set_text(t("tray.config"));
        self.log.set_text(t("tray.log"));
        if let Some(a) = &self.admin {
            a.set_text(t("tray.admin"));
        }
        self.quit.set_text(t("tray.quit"));
        let _ = tray.set_tooltip(Some(t("tray.tooltip")));
    }

    /// Syncs the checkmarks with the current state in lumen.toml.
    fn sync(&self, cfg: &config::Config) {
        check_only(&self.effects, |k| *k == cfg.effect_kind);
        check_only(&self.brightness, |b| (b - cfg.brightness).abs() < 0.01);
        let speed = cfg.effect_raw.speed.unwrap_or(0.5);
        for (item, s, _) in &self.speeds {
            item.set_checked((s - speed).abs() < 0.01);
        }
    }
}

fn check_only<T>(items: &[(CheckMenuItem, T)], pick: impl Fn(&T) -> bool) {
    for (item, v) in items {
        item.set_checked(pick(v));
    }
}

fn write(path: &Path, section: &str, key: &str, value: &str) {
    if let Err(e) = config::set_value(path, section, key, value) {
        log!("couldn't save config: {e:#}");
    }
}

/// Shuts lumen down completely: the service, the window (closes itself) and
/// helpers lumen started, like OpenRGB.
pub fn quit_all() -> ! {
    log!("shutting down");
    crate::procs::kill_all();
    std::process::exit(0);
}

pub fn run(path: PathBuf) -> Result<()> {
    let cfg = config::load(&path).ok();

    let menu = Menu::new();
    let open = MenuItem::new(t("tray.open"), true, None);

    let effect_menu = Submenu::new(t("tray.effect"), true);
    let mut effects = Vec::new();
    for id in EFFECTS {
        let item = CheckMenuItem::new(t(&format!("eff.{id}.name")), true, false, None);
        effect_menu.append(&item)?;
        effects.push((item, id));
    }

    let color_menu = Submenu::new(t("tray.color"), true);
    let mut colors = Vec::new();
    for (hex, key) in COLORS {
        let item = MenuItem::new(t(key), true, None);
        color_menu.append(&item)?;
        colors.push((item, hex, key));
    }

    let bright_menu = Submenu::new(t("tray.brightness"), true);
    let mut brightness = Vec::new();
    for b in BRIGHTNESS {
        let item = CheckMenuItem::new(format!("{} %", (b * 100.0) as u32), true, false, None);
        bright_menu.append(&item)?;
        brightness.push((item, b));
    }

    let speed_menu = Submenu::new(t("tray.speed"), true);
    let mut speeds = Vec::new();
    for (s, key) in SPEEDS {
        let item = CheckMenuItem::new(t(key), true, false, None);
        speed_menu.append(&item)?;
        speeds.push((item, s, key));
    }

    let autostart_item =
        CheckMenuItem::new(t("tray.autostart"), true, autostart::is_enabled(), None);
    let config_item = MenuItem::new(t("tray.config"), true, None);
    let log_item = MenuItem::new(t("tray.log"), true, None);
    let quit = MenuItem::new(t("tray.quit"), true, None);
    let admin = (!autostart::is_admin()).then(|| MenuItem::new(t("tray.admin"), true, None));

    menu.append_items(&[
        &open,
        &PredefinedMenuItem::separator(),
        &effect_menu,
        &color_menu,
        &bright_menu,
        &speed_menu,
        &PredefinedMenuItem::separator(),
        &autostart_item,
        &config_item,
        &log_item,
    ])?;
    if let Some(a) = &admin {
        menu.append(a)?;
    }
    menu.append_items(&[&PredefinedMenuItem::separator(), &quit])?;

    let menus = Menus {
        open,
        effect_menu,
        effects,
        color_menu,
        colors,
        bright_menu,
        brightness,
        speed_menu,
        speeds,
        autostart: autostart_item,
        config: config_item,
        log: log_item,
        admin,
        quit,
    };
    if let Some(c) = &cfg {
        menus.sync(c);
    }

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(t("tray.tooltip"))
        .with_icon(icon()?)
        .build()?;

    // Timer so the loop wakes up regularly to handle clicks and see changes
    unsafe {
        SetTimer(HWND::default(), 0, 100, None);
    }

    let mut kind = cfg
        .as_ref()
        .map(|c| c.effect_kind.clone())
        .unwrap_or_default();
    let mut lang = crate::i18n::current().code;
    let mut mtime: Option<SystemTime> = config::modified(&path);
    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, HWND::default(), 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            handle(&ev.id, &menus, &path, &mut kind);
        }
        // Left click on the icon opens the window
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                open_ui();
            }
        }
        // Pick up changes made in the window (language, checkmarks)
        let m = config::modified(&path);
        if m != mtime {
            mtime = m;
            if let Ok(c) = config::load(&path) {
                crate::i18n::set(&c.language);
                if crate::i18n::current().code != lang {
                    lang = crate::i18n::current().code;
                    menus.relabel(&tray);
                }
                kind = c.effect_kind.clone();
                menus.sync(&c);
            }
        }
    }
    Ok(())
}

fn handle(id: &MenuId, m: &Menus, path: &Path, kind: &mut String) {
    if id == m.quit.id() {
        quit_all();
    }
    if id == m.open.id() {
        open_ui();
        return;
    }
    if id == m.config.id() {
        let _ = Command::new("notepad").arg(path).spawn();
        return;
    }
    if id == m.log.id() {
        let _ = Command::new("notepad")
            .arg(path.with_file_name("lumen.log"))
            .spawn();
        return;
    }
    if m.admin.as_ref().is_some_and(|a| a.id() == id) {
        if !autostart::restart_as_admin() {
            log!("restart as admin was cancelled");
        }
        return;
    }
    if id == m.autostart.id() {
        let want = m.autostart.is_checked();
        if !autostart::set(want) {
            log!("couldn't change autostart");
            m.autostart.set_checked(!want);
        }
        return;
    }
    if let Some((_, key)) = m.effects.iter().find(|(i, _)| i.id() == id) {
        check_only(&m.effects, |k| k == key);
        *kind = key.to_string();
        write(path, "effect", "type", &format!("\"{key}\""));
        return;
    }
    if let Some((_, b)) = m.brightness.iter().find(|(i, _)| i.id() == id) {
        check_only(&m.brightness, |v| v == b);
        write(path, "", "brightness", &format!("{b}"));
        return;
    }
    if let Some((_, s, _)) = m.speeds.iter().find(|(i, _, _)| i.id() == id) {
        for (item, v, _) in &m.speeds {
            item.set_checked(v == s);
        }
        write(path, "effect", "speed", &format!("{s}"));
        return;
    }
    if let Some((_, hex, _)) = m.colors.iter().find(|(i, _, _)| i.id() == id) {
        write(path, "effect", "color", &format!("\"{hex}\""));
        write(path, "effect", "use_theme", "false");
        // Color picked for an effect that has no color setting -> switch to Static
        if !matches!(kind.as_str(), "static" | "breathing" | "stripes" | "comet") {
            *kind = "static".into();
            check_only(&m.effects, |k| *k == "static");
            write(path, "effect", "type", "\"static\"");
        }
    }
}
