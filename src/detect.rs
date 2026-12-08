//! Lists all USB HID devices and flags likely RGB controllers.
//!
//! Categories:
//!  - "LampArray": speaks the Windows Dynamic Lighting standard, controlled directly
//!  - "RGB vendor": known RGB brand, needs its own driver
//!  - "Vendor interface": has a vendor-specific HID interface, which is usually
//!    where RGB/firmware commands go, so it might be controllable
//!
//! RAM, most motherboard headers and GPUs sit on SMBus/I2C instead of USB,
//! so they won't show up here.

use anyhow::Result;
use std::collections::BTreeMap;
use std::fmt::Write;

const LAMPARRAY_USAGE_PAGE: u16 = 0x59;

/// Devices lumen has a native driver for.
fn supported(vid: u16, pid: u16) -> Option<&'static str> {
    match (vid, pid) {
        (0x048D, 0x5702 | 0x8297 | 0x5711) => Some("Gigabyte RGB Fusion 2"),
        _ => None,
    }
}

fn rgb_vendor(vid: u16) -> Option<&'static str> {
    Some(match vid {
        0x1532 => "Razer",
        0x046D => "Logitech",
        0x1B1C => "Corsair",
        0x0B05 => "ASUS",
        0x1038 => "SteelSeries",
        0x0951 => "Kingston/HyperX",
        0x03F0 => "HP/HyperX",
        0x1462 => "MSI",
        0x048D => "ITE (Mainboard-RGB, z. B. Gigabyte)",
        0x2516 => "Cooler Master",
        0x1E71 => "NZXT",
        0x0CF2 => "ENE/Lian Li",
        0x3434 => "Keychron",
        0x320F => "Evision (Tastatur-Controller)",
        0x258A => "Sinowealth (Tastatur/Maus-Controller)",
        _ => return None,
    })
}

#[derive(Default)]
struct Entry {
    manufacturer: String,
    product: String,
    usage_pages: Vec<u16>,
}

pub fn scan() -> Result<String> {
    let api = hidapi::HidApi::new()?;
    // One physical device often exposes several interfaces, group them by VID:PID
    let mut devices: BTreeMap<(u16, u16), Entry> = BTreeMap::new();

    for d in api.device_list() {
        let e = devices.entry((d.vendor_id(), d.product_id())).or_default();
        if e.product.is_empty() {
            e.product = d.product_string().unwrap_or("").trim().to_string();
        }
        if e.manufacturer.is_empty() {
            e.manufacturer = d.manufacturer_string().unwrap_or("").trim().to_string();
        }
        if !e.usage_pages.contains(&d.usage_page()) {
            e.usage_pages.push(d.usage_page());
        }
    }

    let mut lamp = String::new();
    let mut known = String::new();
    let mut vendor_if = String::new();
    let mut other = String::new();

    for ((vid, pid), e) in &devices {
        let pages: Vec<String> = e.usage_pages.iter().map(|p| format!("{p:#06X}")).collect();
        let line = format!(
            "  {vid:04X}:{pid:04X}  {} {}  [Usage Pages: {}]\n",
            e.manufacturer,
            e.product,
            pages.join(", ")
        );
        if let Some(drv) = supported(*vid, *pid) {
            lamp.push_str(&format!("  [lumen-Treiber: {drv}]{}", &line[1..]));
        } else if e.usage_pages.contains(&LAMPARRAY_USAGE_PAGE) {
            lamp.push_str(&format!("  [LampArray]{}", &line[1..]));
        } else if let Some(v) = rgb_vendor(*vid) {
            let _ = write!(known, "{}", line.replacen("  ", &format!("  ({v}) "), 1));
        } else if e.usage_pages.iter().any(|&p| p >= 0xFF00) {
            vendor_if.push_str(&line);
        } else {
            other.push_str(&line);
        }
    }

    let none = "  (none)\n";
    let or_none = |s: &String| {
        if s.is_empty() {
            none.to_string()
        } else {
            s.clone()
        }
    };

    let mut r = String::new();
    r.push_str("=== lumen device scan ===\n\n");
    r.push_str("[1] Supported by lumen (controlled automatically):\n");
    r.push_str(&or_none(&lamp));
    r.push_str("\n[2] Known RGB vendors (no driver yet):\n");
    r.push_str(&or_none(&known));
    r.push_str("\n[3] Devices with a vendor interface (possible RGB controllers):\n");
    r.push_str(&or_none(&vendor_if));
    r.push_str("\n[4] Other HID devices:\n");
    r.push_str(&or_none(&other));
    r.push_str(
        "\nNote: RAM, GPUs and many motherboard RGB headers use SMBus\n\
         and don't show up here. Please list the models of those parts separately.\n",
    );
    Ok(r)
}
