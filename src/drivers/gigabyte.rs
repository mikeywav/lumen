//! Gigabyte RGB Fusion 2.0 (USB controllers IT5702 / IT8297 / IT5711).
//! Found on a lot of Gigabyte boards, e.g. B550M DS3H, B550 AORUS, X570 ...
//!
//! Protocol (64-byte HID feature reports, report ID 0xCC), based on the
//! public OpenRGB / liquidctl documentation:
//!   0x20+n  effect packet for fixed zone n (12V RGB headers, board LEDs)
//!   0x28    apply effects
//!   0x31    beat/audio mode on/off
//!   0x32    disable built-in ARGB header effects (direct mode)
//!   0x34    LED count of the ARGB headers
//!   0x48    Windows LampArray mode on/off
//!   0x58/59 per-LED colors for D_LED1 / D_LED2
//!   0x60    query hardware info

use super::Device;
use crate::config::GigabyteCfg;
use crate::effects::Rgb;
use anyhow::{anyhow, Result};
use hidapi::{HidApi, HidDevice};
use std::cell::RefCell;
use std::rc::Rc;

const VID: u16 = 0x048D;
const PIDS: [u16; 3] = [0x5702, 0x8297, 0x5711];
const USAGE_PAGE: u16 = 0xFF89;
const REPORT_ID: u8 = 0xCC;
const LEN: usize = 64;

/// Fixed zones (index = bit in the zone mask). 5 and 6 are the ARGB headers.
const FIXED_ZONES: [u8; 6] = [0, 1, 2, 3, 4, 7];
const EFFECT_STATIC: u8 = 1;
const ARGB_HEADERS: [u8; 2] = [0x58, 0x59];
const LEDS_PER_PACKET: usize = 19;

struct Controller {
    dev: HidDevice,
}

impl Controller {
    fn send(&self, pkt: &[u8; LEN]) -> Result<()> {
        self.dev.send_feature_report(pkt)?;
        Ok(())
    }

    fn cmd(&self, a: u8, b: u8) -> Result<()> {
        let mut p = [0u8; LEN];
        p[0] = REPORT_ID;
        p[1] = a;
        p[2] = b;
        self.send(&p)
    }

    /// Returns (product name, support_cmd_flag, D_LED1 calibration, D_LED2 calibration).
    fn info(&self) -> Result<(String, u8, Option<[usize; 3]>, Option<[usize; 3]>)> {
        self.cmd(0x60, 0x00)?;
        let mut buf = [0u8; LEN];
        buf[0] = REPORT_ID;
        let n = self.dev.get_feature_report(&mut buf)?;
        if n < 40 {
            return Err(anyhow!("Hardware-Info zu kurz ({n} Bytes)"));
        }
        let name: String = buf[12..40]
            .iter()
            .take_while(|&&c| c != 0)
            .map(|&c| c as char)
            .collect();
        // ARGB header calibration starts at byte 44 (4 bytes each)
        let (cal1, cal2) = if n >= 52 {
            (
                parse_calibration(&buf[44..48]),
                parse_calibration(&buf[48..52]),
            )
        } else {
            (None, None)
        };
        Ok((name.trim().to_string(), buf[11], cal1, cal2))
    }

    fn init(&self, cmd_flag: u8, cfg: &GigabyteCfg) -> Result<()> {
        if cmd_flag >= 0x02 {
            // LampArray off, otherwise Windows fights us over the LEDs
            self.cmd(0x48, 0x00)?;
        }
        // reset zones
        for z in 0x20..=0x27u8 {
            self.cmd(z, 0x00)?;
        }
        self.cmd(0x28, 0xFF)?;
        self.cmd(0x31, 0x00)?; // beat mode off

        // put the ARGB headers in direct mode and set the LED count
        let code = |n: usize| match n {
            0..=32 => 0u8,
            33..=64 => 1,
            65..=256 => 2,
            257..=512 => 3,
            _ => 4,
        };
        let mut mask = 0u8;
        if cfg.d_led1 > 0 {
            mask |= 0b01;
        }
        if cfg.d_led2 > 0 {
            mask |= 0b10;
        }
        self.cmd(0x32, mask)?;
        self.cmd(0x34, (code(cfg.d_led2) << 4) | code(cfg.d_led1))?;
        Ok(())
    }

    fn set_fixed(&self, c: Rgb) -> Result<()> {
        for &zone in &FIXED_ZONES {
            let mut p = [0u8; LEN];
            p[0] = REPORT_ID;
            p[1] = 0x20 + zone;
            p[2..6].copy_from_slice(&(1u32 << zone).to_le_bytes());
            p[11] = EFFECT_STATIC;
            p[12] = 0xFF; // full brightness (brightness is already baked into the color)
            p[13] = 0x00;
            // color as 0x00RRGGBB, little endian
            p[14] = c.b;
            p[15] = c.g;
            p[16] = c.r;
            self.send(&p)?;
        }
        self.cmd(0x28, 0xFF)
    }

    fn set_strip(&self, header: u8, colors: &[Rgb], order: [usize; 3]) -> Result<()> {
        for (chunk_idx, chunk) in colors.chunks(LEDS_PER_PACKET).enumerate() {
            let mut p = [0u8; LEN];
            p[0] = REPORT_ID;
            p[1] = header;
            let offset = (chunk_idx * LEDS_PER_PACKET * 3) as u16;
            p[2..4].copy_from_slice(&offset.to_le_bytes());
            p[4] = (chunk.len() * 3) as u8;
            for (i, c) in chunk.iter().enumerate() {
                let rgb = [c.r, c.g, c.b];
                let at = 5 + i * 3;
                p[at] = rgb[order[0]];
                p[at + 1] = rgb[order[1]];
                p[at + 2] = rgb[order[2]];
            }
            self.send(&p)?;
        }
        Ok(())
    }
}

/// Calibration from the controller: bytes 0/1/2 say where blue, green and red
/// sit in the data stream. Returns the send order (like parse_order), or None
/// if the values don't make sense.
fn parse_calibration(b: &[u8]) -> Option<[usize; 3]> {
    let (pos_b, pos_g, pos_r) = (b[0] as usize, b[1] as usize, b[2] as usize);
    if pos_r > 2 || pos_g > 2 || pos_b > 2 || pos_r == pos_g || pos_g == pos_b || pos_r == pos_b {
        return None;
    }
    let mut order = [0usize; 3];
    order[pos_r] = 0;
    order[pos_g] = 1;
    order[pos_b] = 2;
    Some(order)
}

fn order_name(o: [usize; 3]) -> String {
    o.iter().map(|&i| ['R', 'G', 'B'][i]).collect()
}

/// "GRB" -> [1, 0, 2], the order R/G/B get sent in.
fn parse_order(s: &str) -> [usize; 3] {
    let s = s.to_uppercase();
    let idx = |ch: char| match ch {
        'R' => Some(0),
        'G' => Some(1),
        'B' => Some(2),
        _ => None,
    };
    let v: Vec<usize> = s.chars().filter_map(idx).collect();
    if v.len() == 3 && v[0] != v[1] && v[1] != v[2] && v[0] != v[2] {
        [v[0], v[1], v[2]]
    } else {
        [0, 1, 2]
    }
}

enum Kind {
    Fixed,
    Strip { header: u8, order: [usize; 3] },
}

pub struct FusionZone {
    ctl: Rc<RefCell<Controller>>,
    name: String,
    kind: Kind,
    positions: Vec<(f32, f32)>,
    last: Vec<Rgb>,
}

impl Device for FusionZone {
    fn name(&self) -> &str {
        &self.name
    }

    fn positions(&self) -> &[(f32, f32)] {
        &self.positions
    }

    fn invalidate(&mut self) {
        self.last.clear();
    }

    fn set_colors(&mut self, colors: &[Rgb]) -> Result<()> {
        // only send when something changed
        if colors == self.last.as_slice() {
            return Ok(());
        }
        let ctl = self.ctl.borrow();
        match self.kind {
            Kind::Fixed => ctl.set_fixed(colors.first().copied().unwrap_or(Rgb::BLACK))?,
            Kind::Strip { header, order } => ctl.set_strip(header, colors, order)?,
        }
        self.last.clear();
        self.last.extend_from_slice(colors);
        Ok(())
    }
}

fn strip_positions(n: usize) -> Vec<(f32, f32)> {
    (0..n)
        .map(|i| {
            (
                if n > 1 {
                    i as f32 / (n - 1) as f32
                } else {
                    0.5
                },
                0.5,
            )
        })
        .collect()
}

pub fn discover(
    api: &HidApi,
    cfg: &GigabyteCfg,
    excluded: &dyn Fn(&str) -> bool,
) -> Vec<Box<dyn Device>> {
    let mut out: Vec<Box<dyn Device>> = Vec::new();
    let info = api.device_list().find(|d| {
        d.vendor_id() == VID && PIDS.contains(&d.product_id()) && d.usage_page() == USAGE_PAGE
    });
    let Some(info) = info else { return out };

    let ctl = match info.open_device(api) {
        Ok(dev) => Controller { dev },
        Err(e) => {
            crate::log!("found Gigabyte RGB Fusion 2 but couldn't open it: {e}");
            return out;
        }
    };
    let (product, flag, cal1, cal2) = ctl.info().unwrap_or_else(|e| {
        crate::log!("Gigabyte: couldn't read hardware info ({e:#}), continuing anyway");
        (String::new(), 0, None, None)
    });
    let base_name = if product.is_empty() {
        "Gigabyte RGB Fusion 2".to_string()
    } else {
        product.clone()
    };
    let zone_names = [
        format!("{base_name} Mainboard"),
        format!("{base_name} D_LED1"),
        format!("{base_name} D_LED2"),
    ];
    // Everything excluded: don't init the controller so other apps keep it
    if zone_names.iter().all(|n| excluded(n)) {
        crate::log!("Gigabyte controller is excluded, leaving it alone");
        return out;
    }
    if let Err(e) = ctl.init(flag, cfg) {
        crate::log!("Gigabyte: Initialisierung fehlgeschlagen: {e:#}");
        return out;
    }
    let base = if product.is_empty() {
        "Gigabyte RGB Fusion 2".to_string()
    } else {
        product
    };
    crate::log!(
        "Gigabyte-Controller: {base} (PID {:04X})",
        info.product_id()
    );

    let ctl = Rc::new(RefCell::new(ctl));
    // "auto": order from the controller calibration, otherwise GRB (most common LED chip)
    let auto = cfg.argb_order.trim().eq_ignore_ascii_case("auto");
    let orders = [cal1, cal2].map(|cal| match (auto, cal) {
        (true, Some(o)) => (o, "vom Controller"),
        (true, None) => (parse_order("GRB"), "Standard"),
        (false, _) => (parse_order(&cfg.argb_order), "aus Einstellungen"),
    });

    out.push(Box::new(FusionZone {
        ctl: ctl.clone(),
        name: format!("{base} Mainboard"),
        kind: Kind::Fixed,
        positions: vec![(0.5, 0.5)],
        last: Vec::new(),
    }));
    for (i, (&n, &header)) in [cfg.d_led1, cfg.d_led2]
        .iter()
        .zip(&ARGB_HEADERS)
        .enumerate()
    {
        if n > 0 {
            let (order, source) = orders[i];
            crate::log!(
                "  D_LED{}: Farbreihenfolge {} ({source})",
                i + 1,
                order_name(order)
            );
            out.push(Box::new(FusionZone {
                ctl: ctl.clone(),
                name: format!("{base} D_LED{}", i + 1),
                kind: Kind::Strip { header, order },
                positions: strip_positions(n),
                last: Vec::new(),
            }));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_parsing() {
        assert_eq!(parse_order("RGB"), [0, 1, 2]);
        assert_eq!(parse_order("grb"), [1, 0, 2]);
        assert_eq!(parse_order("BGR"), [2, 1, 0]);
        assert_eq!(parse_order("RRB"), [0, 1, 2]);
    }

    #[test]
    fn calibration_parsing() {
        // blue at 2, green at 0, red at 1 -> sent as G, R, B
        assert_eq!(parse_calibration(&[2, 0, 1, 0]), Some([1, 0, 2]));
        assert_eq!(order_name([1, 0, 2]), "GRB");
        assert_eq!(
            parse_calibration(&[0, 1, 2, 0]).map(order_name),
            Some("BGR".into())
        );
        assert_eq!(parse_calibration(&[0, 0, 0, 0]), None);
        assert_eq!(parse_calibration(&[0xff, 0xff, 0xff, 0xff]), None);
    }

    #[test]
    fn strip_pos_range() {
        let p = strip_positions(5);
        assert_eq!(p.first().unwrap().0, 0.0);
        assert_eq!(p.last().unwrap().0, 1.0);
    }
}
