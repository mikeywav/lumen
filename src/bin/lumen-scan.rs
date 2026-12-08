//! Device scan: shows what lumen finds and saves the report as scan-report.txt
//! next to the exe. Attach it to an issue if your device isn't supported yet.

use lumen::drivers;

fn main() {
    let mut report = match lumen::detect::scan() {
        Ok(r) => r,
        Err(e) => format!("HID-Scan fehlgeschlagen: {e:#}\n"),
    };

    report.push_str("\n=== Direkt steuerbar (LampArray) ===\n");
    // Only LampArray here. USB controllers aren't touched during the scan
    // so your LEDs don't get reset.
    let cfg = lumen::config::parse(lumen::config::DEFAULT_CONFIG).expect("default config");
    let devs = drivers::discover(&cfg, None);
    if devs.is_empty() {
        report.push_str("  (none)\n");
    }
    for d in &devs {
        report.push_str(&format!("  {} – {} LEDs\n", d.name(), d.positions().len()));
    }

    print!("{report}");
    if let Ok(exe) = std::env::current_exe() {
        let out = exe.with_file_name("scan-report.txt");
        if std::fs::write(&out, &report).is_ok() {
            println!("\nBericht gespeichert: {}", out.display());
        }
    }
    println!("\nPress Enter to close...");
    let _ = std::io::stdin().read_line(&mut String::new());
}
