//! "Start with Windows" and admin rights.
//!
//! - Without admin: Run key in the registry (current user only).
//! - With admin (needed for RAM RGB): a scheduled task with highest privileges,
//!   so lumen starts elevated at logon without a UAC prompt.

use std::os::windows::process::CommandExt;
use std::process::Command;

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "lumen";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn run(cmd: &str, args: &[&str]) -> bool {
    Command::new(cmd)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn is_admin() -> bool {
    unsafe { windows::Win32::UI::Shell::IsUserAnAdmin().as_bool() }
}

fn exe() -> Option<String> {
    std::env::current_exe()
        .ok()
        .map(|p| p.display().to_string())
}

fn task_exists() -> bool {
    run("schtasks", &["/query", "/tn", NAME])
}

fn run_key_exists() -> bool {
    run("reg", &["query", RUN_KEY, "/v", NAME])
}

pub fn is_enabled() -> bool {
    task_exists() || run_key_exists()
}

pub fn set(enabled: bool) -> bool {
    let Some(exe) = exe() else { return false };
    if !enabled {
        let a = !task_exists() || run("schtasks", &["/delete", "/tn", NAME, "/f"]);
        let b = !run_key_exists() || run("reg", &["delete", RUN_KEY, "/v", NAME, "/f"]);
        return a && b;
    }
    let quoted = format!("\"{exe}\" --background");
    if is_admin() {
        // Remove the old Run key so lumen doesn't start twice
        if run_key_exists() {
            run("reg", &["delete", RUN_KEY, "/v", NAME, "/f"]);
        }
        run(
            "schtasks",
            &[
                "/create", "/tn", NAME, "/tr", &quoted, "/sc", "onlogon", "/rl", "highest", "/f",
            ],
        )
    } else {
        run(
            "reg",
            &[
                "add", RUN_KEY, "/v", NAME, "/t", "REG_SZ", "/d", &quoted, "/f",
            ],
        )
    }
}

/// Restarts lumen elevated (UAC prompt). The new instance waits until this one
/// has exited.
pub fn restart_as_admin() -> bool {
    let Some(exe) = exe() else { return false };
    let ps = format!(
        "Start-Process -FilePath '{}' -ArgumentList '--wait-for-old' -Verb RunAs",
        exe.replace('\'', "''")
    );
    let ok = run(
        "powershell",
        &["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps],
    );
    if ok {
        // Also close our own OpenRGB, the new instance restarts it with admin rights
        crate::procs::kill_all();
        std::process::exit(0);
    }
    false
}
