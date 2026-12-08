//! Device drivers. Each driver returns devices that implement `Device`.
//! New drivers get hooked up in `discover()`.

use crate::config::Config;
use crate::effects::Rgb;
use anyhow::Result;
use hidapi::HidApi;

#[cfg(windows)]
pub mod corsair_ram;
pub mod gigabyte;
#[cfg(windows)]
pub mod lamparray;
pub mod openrgb;

pub trait Device {
    /// Display name, also used for [[device]] overrides in the config.
    fn name(&self) -> &str;
    /// Normalized LED positions (0..1), one per LED.
    fn positions(&self) -> &[(f32, f32)];
    /// Exactly one color per LED, in the same order as `positions()`.
    fn set_colors(&mut self, colors: &[Rgb]) -> Result<()>;
    /// Forgets the last sent colors so the next frame resends everything
    /// (e.g. after another app had the device).
    fn invalidate(&mut self) {}
    /// Does the device come through OpenRGB? (Then lumen can tell OpenRGB to let go of it.)
    fn via_openrgb(&self) -> bool {
        false
    }
}

/// Finds all controllable devices.
pub fn discover(cfg: &Config, api: Option<&HidApi>) -> Vec<Box<dyn Device>> {
    let mut devices: Vec<Box<dyn Device>> = Vec::new();

    if let Some(api) = api {
        devices.extend(gigabyte::discover(api, &cfg.gigabyte, &|n: &str| {
            crate::config::is_excluded(&cfg.exclude, n)
        }));
        // more USB drivers go here, e.g.
        // devices.extend(mad60he::discover(api));
    }

    // RAM over SMBus (needs PawnIO + admin)
    #[cfg(windows)]
    if api.is_some() {
        match crate::smbus::Smbus::open_piix4(0) {
            Ok(bus) => {
                let ram = corsair_ram::discover(&std::rc::Rc::new(bus));
                if ram.is_empty() {
                    crate::log!("SMBus ready, but no supported RGB RAM found");
                }
                devices.extend(ram);
            }
            Err(e) => crate::log!("RAM control not available: {e:#}"),
        }
    }

    #[cfg(windows)]
    match lamparray::discover() {
        Ok(found) => devices.extend(found),
        Err(e) => crate::log!("LampArray-Suche fehlgeschlagen: {e:#}"),
    }

    // Everything else goes through OpenRGB. Devices lumen already drives itself are
    // skipped so two programs never write to the same LEDs.
    if cfg.openrgb.enabled {
        let has_gigabyte = devices
            .iter()
            .any(|d| d.name().to_lowercase().contains("gigabyte"));
        let has_ram = devices.iter().any(|d| d.name().contains("Vengeance"));
        let native: Vec<String> = devices.iter().map(|d| d.name().to_lowercase()).collect();
        devices.extend(openrgb::discover(cfg.openrgb.port, |c| {
            let name = c.name.to_lowercase();
            let vendor = c.vendor.to_lowercase();
            (has_gigabyte
                && c.kind == openrgb::TYPE_MOTHERBOARD
                && (vendor.contains("gigabyte")
                    || name.contains("gigabyte")
                    || name.contains("fusion")))
                || (has_ram && name.contains("vengeance"))
                || native.iter().any(|n| n == &name)
                || crate::config::is_excluded(&cfg.exclude, &c.name)
        }));
    }

    // drop excluded devices entirely
    devices.retain(|d| !crate::config::is_excluded(&cfg.exclude, d.name()));
    devices
}

/// Short fingerprint of all connected HID devices. When it changes something was
/// plugged in or out and devices get scanned again.
pub fn hid_signature(api: &mut HidApi) -> Vec<(u16, u16, u16)> {
    let _ = api.refresh_devices();
    let mut v: Vec<_> = api
        .device_list()
        .map(|d| (d.vendor_id(), d.product_id(), d.usage_page()))
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}
