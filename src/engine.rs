//! Main loop: reloads the config, finds devices and sends frames.
//! Also writes lumen-status.txt so the UI can show devices and RAM usage.

use crate::config::{self, Config};
use crate::drivers::{self, Device};
use crate::effects::{Ctx, Rgb};
use crate::log;
use hidapi::HidApi;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const CONFIG_CHECK: Duration = Duration::from_millis(250);
const HOTPLUG_CHECK: Duration = Duration::from_secs(5);
const STATUS_INTERVAL: Duration = Duration::from_secs(3);
const IDLE_SLEEP: Duration = Duration::from_millis(100);
/// How often to check whether OpenRGB is reachable (again)
const OPENRGB_CHECK: Duration = Duration::from_secs(8);
/// How often to look for other RGB apps (NGENUITY, iCUE, ...)
const APPS_CHECK: Duration = Duration::from_secs(3);

/// Separate config folder for the OpenRGB instance lumen starts. Excluded devices
/// get their detectors turned off there so OpenRGB never opens them (some devices,
/// like the HyperX QuadCast, otherwise get spammed with data by OpenRGB).
fn openrgb_config_dir() -> Option<PathBuf> {
    let dir = std::env::current_exe()
        .ok()?
        .with_file_name("openrgb-config");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

fn json_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Remembered OpenRGB device names, so lumen can disable them after a restart
/// even if OpenRGB doesn't report them right now.
fn load_known() -> BTreeSet<String> {
    openrgb_config_dir()
        .and_then(|d| std::fs::read_to_string(d.join("lumen-known-devices.txt")).ok())
        .map(|t| {
            t.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

fn remember_known(known: &mut BTreeSet<String>, devices: &[Box<dyn Device>]) {
    let before = known.len();
    known.extend(
        devices
            .iter()
            .filter(|d| d.via_openrgb())
            .map(|d| d.name().to_string()),
    );
    if known.len() != before {
        if let Some(d) = openrgb_config_dir() {
            let text: Vec<&str> = known.iter().map(String::as_str).collect();
            let _ = std::fs::write(d.join("lumen-known-devices.txt"), text.join("\n"));
        }
    }
}

/// Devices our OpenRGB shouldn't open: excluded ones and ones another app
/// (e.g. NGENUITY) currently owns.
fn openrgb_disabled(
    cfg: &Config,
    known: &BTreeSet<String>,
    running: &[String],
) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = cfg.exclude.iter().map(|e| e.trim().to_string()).collect();
    out.extend(
        known
            .iter()
            .filter(|n| held_by(cfg, running, n).is_some())
            .cloned(),
    );
    out
}

/// Writes OpenRGB.json with the detectors turned off.
fn write_openrgb_config(dir: &Path, disabled: &BTreeSet<String>) {
    let detectors: Vec<String> = disabled
        .iter()
        .map(|name| format!("{}: false", json_str(name)))
        .collect();
    let json = format!(
        "{{\n  \"Detectors\": {{\n    \"detectors\": {{ {} }}\n  }}\n}}\n",
        detectors.join(", ")
    );
    let _ = std::fs::write(dir.join("OpenRGB.json"), json);
}

/// Starts OpenRGB hidden with the SDK server, if it's installed and not running yet.
fn launch_openrgb(cfg: &Config, disabled: &BTreeSet<String>) {
    if !cfg.openrgb.enabled || !cfg.openrgb.autostart {
        return;
    }
    if drivers::openrgb::server_available(cfg.openrgb.port) {
        return;
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(p) = &cfg.openrgb.path {
        candidates.push(PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe() {
        candidates.push(exe.with_file_name("OpenRGB").join("OpenRGB.exe"));
    }
    for base in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Ok(dir) = std::env::var(base) {
            candidates.push(PathBuf::from(&dir).join("OpenRGB").join("OpenRGB.exe"));
            candidates.push(
                PathBuf::from(&dir)
                    .join("Programs")
                    .join("OpenRGB")
                    .join("OpenRGB.exe"),
            );
        }
    }
    let Some(exe) = candidates.into_iter().find(|p| p.is_file()) else {
        return;
    };
    let mut cmd = std::process::Command::new(&exe);
    // Without --gui OpenRGB runs headless: no window, just the SDK server
    cmd.args(["--server", "--server-port", &cfg.openrgb.port.to_string()]);
    if let Some(conf) = openrgb_config_dir() {
        write_openrgb_config(&conf, disabled);
        cmd.arg("--config").arg(&conf);
    }
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    match cmd.spawn() {
        Ok(child) => {
            log!("OpenRGB im Hintergrund gestartet: {}", exe.display());
            // closed together with lumen
            crate::procs::set_openrgb(child);
        }
        Err(e) => log!("couldn't start OpenRGB: {e}"),
    }
}

fn open_devices(cfg: &Config, api: Option<&HidApi>) -> Vec<Box<dyn Device>> {
    let devices = drivers::discover(cfg, api);
    log!("{} device(s) active:", devices.len());
    for d in &devices {
        log!("  - {} ({} LEDs)", d.name(), d.positions().len());
    }
    devices
}

pub fn status_path() -> PathBuf {
    std::env::current_exe()
        .map(|p| p.with_file_name("lumen-status.txt"))
        .unwrap_or_else(|_| PathBuf::from("lumen-status.txt"))
}

/// Working set of this process in KB (Windows only, 0 elsewhere).
fn own_ram_kb() -> u64 {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::ProcessStatus::{
            GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        use windows::Win32::System::Threading::GetCurrentProcess;
        let mut pmc = PROCESS_MEMORY_COUNTERS::default();
        let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, size).is_ok() {
            return (pmc.WorkingSetSize / 1024) as u64;
        }
    }
    0
}

/// Which other app currently owns a device (None = lumen controls it).
fn held_by(cfg: &Config, running: &[String], device: &str) -> Option<String> {
    cfg.yield_apps
        .iter()
        .find(|r| r.is_running(running) && r.covers(device))
        .map(|r| r.label())
}

fn write_status(devices: &[Box<dyn Device>], cfg: &Config, running: &[String]) {
    #[cfg(windows)]
    let admin = crate::autostart::is_admin();
    #[cfg(not(windows))]
    let admin = false;
    let mut s = format!("ram_kb={}\nadmin={}\n", own_ram_kb(), admin as u8);
    for d in devices {
        let state = held_by(cfg, running, d.name())
            .map(|a| format!("held:{a}"))
            .unwrap_or_else(|| "on".into());
        s.push_str(&format!(
            "device={}|{}|{}\n",
            d.name().replace('|', "/"),
            d.positions().len(),
            state
        ));
    }
    for r in cfg.yield_apps.iter().filter(|r| r.is_running(running)) {
        s.push_str(&format!("app={}\n", r.raw));
    }
    let _ = std::fs::write(status_path(), s);
}

pub fn run(path: &Path) -> ! {
    let mut cfg = config::load(path).unwrap_or_else(|e| {
        log!("config error, using defaults: {e:#}");
        config::parse(config::DEFAULT_CONFIG).expect("default config is valid")
    });
    let creations = config::creations_path(path);
    let mut mtime = (config::modified(path), config::modified(&creations));

    let mut api = match HidApi::new() {
        Ok(a) => Some(a),
        Err(e) => {
            log!("USB HID not available: {e}");
            None
        }
    };
    let mut running = crate::procs::running_processes();
    // Names of every device that ever came through OpenRGB, even disabled ones
    let mut openrgb_known = load_known();
    let mut openrgb_off = openrgb_disabled(&cfg, &openrgb_known, &running);
    launch_openrgb(&cfg, &openrgb_off);
    let mut signature = api.as_mut().map(drivers::hid_signature).unwrap_or_default();
    let mut devices = open_devices(&cfg, api.as_ref());
    remember_known(&mut openrgb_known, &devices);
    // Devices another app has right now, lumen doesn't send anything there
    let mut held: Vec<bool> = Vec::new();
    write_status(&devices, &cfg, &running);

    #[cfg(windows)]
    let mut capturer: Option<crate::screen::Capturer> = None;

    let start = Instant::now();
    let mut last_cfg_check = Instant::now();
    let mut last_hotplug = Instant::now();
    let mut last_status = Instant::now();
    let mut last_openrgb = Instant::now();
    let mut openrgb_count: Option<u32> = None;
    let mut last_apps = Instant::now();
    let mut buf: Vec<Rgb> = Vec::new();

    loop {
        let frame_start = Instant::now();
        let mut rediscover = false;

        if last_cfg_check.elapsed() >= CONFIG_CHECK {
            last_cfg_check = Instant::now();
            let m = (config::modified(path), config::modified(&creations));
            if m != mtime {
                mtime = m;
                match config::load(path) {
                    Ok(c) => {
                        let exclude_changed = c.exclude != cfg.exclude;
                        rediscover = c.gigabyte != cfg.gigabyte
                            || c.rescan != cfg.rescan
                            || c.openrgb != cfg.openrgb
                            || exclude_changed;
                        cfg = c;
                        // Exclude list changed: restart our OpenRGB with the new list
                        // so it stops opening excluded devices
                        if exclude_changed {
                            // re-evaluate right away
                            last_apps = Instant::now()
                                .checked_sub(APPS_CHECK)
                                .unwrap_or_else(Instant::now);
                        }
                    }
                    Err(e) => log!("config error, keeping previous settings: {e:#}"),
                }
            }
        }

        if last_hotplug.elapsed() >= HOTPLUG_CHECK {
            last_hotplug = Instant::now();
            if let Some(a) = api.as_mut() {
                let sig = drivers::hid_signature(a);
                if sig != signature {
                    signature = sig;
                    log!("devices plugged/unplugged, rescanning...");
                    rediscover = true;
                }
            }
        }

        // OpenRGB needs a few seconds after startup for its own device scan.
        // Once the server is (back) up, read the devices again.
        if cfg.openrgb.enabled && last_openrgb.elapsed() >= OPENRGB_CHECK {
            last_openrgb = Instant::now();
            let count = drivers::openrgb::controller_count(cfg.openrgb.port);
            if count != openrgb_count {
                match count {
                    Some(n) => log!("OpenRGB reports {n} device(s)"),
                    None if openrgb_count.is_some() => log!("OpenRGB not reachable anymore"),
                    None => {}
                }
                // On the very first pass discover() already queried OpenRGB
                if openrgb_count.is_some() || count.is_some_and(|n| n > 0) {
                    rediscover = true;
                }
                openrgb_count = count;
            }
        }

        if last_apps.elapsed() >= APPS_CHECK {
            last_apps = Instant::now();
            let now = crate::procs::running_processes();
            if now != running {
                running = now;
                write_status(&devices, &cfg, &running);
            }
            // Restart our OpenRGB if it has to release or take back devices
            let off = openrgb_disabled(&cfg, &openrgb_known, &running);
            if off != openrgb_off {
                openrgb_off = off;
                if crate::procs::kill_openrgb() {
                    log!("restarting OpenRGB with the updated device list");
                    std::thread::sleep(Duration::from_millis(500));
                    launch_openrgb(&cfg, &openrgb_off);
                    openrgb_count = None;
                    rediscover = true;
                }
            }
        }

        if rediscover {
            devices.clear(); // close old handles
            devices = open_devices(&cfg, api.as_ref());
            remember_known(&mut openrgb_known, &devices);
            held.clear();
            write_status(&devices, &cfg, &running);
        } else if last_status.elapsed() >= STATUS_INTERVAL {
            last_status = Instant::now();
            write_status(&devices, &cfg, &running);
        }

        // release or reclaim devices
        held.resize(devices.len(), false);
        for (i, d) in devices.iter_mut().enumerate() {
            let h = held_by(&cfg, &running, d.name());
            let now_held = h.is_some();
            if now_held != held[i] {
                match &h {
                    Some(app) => log!("{} is running, releasing {}", app, d.name()),
                    None => {
                        log!("{} is controlled by lumen again", d.name());
                        d.invalidate(); // resend everything
                    }
                }
                held[i] = now_held;
            }
        }

        let animated = devices
            .iter()
            .any(|d| cfg.effect_for(d.name()).is_animated());
        let _ = &held;
        let needs_screen = devices
            .iter()
            .any(|d| cfg.effect_for(d.name()).needs_screen());

        // only capture the screen while Screen Ambience is active
        #[cfg(windows)]
        let screen = if needs_screen {
            if capturer.is_none() {
                capturer = crate::screen::Capturer::new();
            }
            capturer.as_mut().map(|c| {
                c.capture();
                &c.grid
            })
        } else {
            capturer = None;
            None
        };
        #[cfg(not(windows))]
        let screen = {
            let _ = needs_screen;
            None
        };

        // Render every tick, drivers only send when something changed.
        let ctx = Ctx {
            t: start.elapsed().as_secs_f32(),
            screen,
        };
        for (i, d) in devices.iter_mut().enumerate() {
            if held[i] {
                continue;
            }
            let effect = cfg.effect_for(d.name());
            buf.clear();
            buf.extend(
                d.positions()
                    .iter()
                    .map(|&(x, y)| effect.color_at(&ctx, x, y).scale(cfg.brightness)),
            );
            if let Err(e) = d.set_colors(&buf) {
                log!("{}: Senden fehlgeschlagen: {e:#}", d.name());
            }
        }

        let target = if animated {
            Duration::from_secs_f32(1.0 / cfg.fps as f32)
        } else {
            IDLE_SLEEP
        };
        if let Some(rest) = target.checked_sub(frame_start.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}
