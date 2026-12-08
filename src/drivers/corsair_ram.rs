//! Corsair Vengeance RGB Pro (DDR4) over SMBus.
//!
//! Protocol based on the public OpenRGB documentation:
//!   Detection: addresses 0x58-0x5F, register 0x43 == 0x1C, register 0x44 == 0x03/0x04
//!   Direct colors: 0x26 = 0x02, 0x21 = 0x00, then R, G, B, 0xFF per LED to 0x20,
//!                  and finally 0x82 = 0x02 (apply)
//! Each stick has 10 LEDs.

use super::Device;
use crate::effects::Rgb;
use crate::smbus::Smbus;
use anyhow::Result;
use std::rc::Rc;
use std::time::{Duration, Instant};

const LEDS: usize = 10;
const REG_COMMAND: u8 = 0x20;
/// SMBus is slow (one transaction per byte), so cap it at ~12 updates/s.
/// Otherwise the RAM flickers and other tools have to wait ages for the bus.
const MIN_INTERVAL: Duration = Duration::from_millis(80);

pub struct VengeancePro {
    bus: Rc<Smbus>,
    addr: u8,
    name: String,
    positions: Vec<(f32, f32)>,
    last: Vec<Rgb>,
    last_send: Option<Instant>,
}

fn is_vengeance_pro(bus: &Smbus, addr: u8) -> bool {
    bus.locked(|b| {
        let a = b.read_byte_data(addr, 0x43)?;
        let c = b.read_byte_data(addr, 0x44)?;
        Ok(a == 0x1C && (c == 0x03 || c == 0x04))
    })
    .unwrap_or(false)
}

pub fn discover(bus: &Rc<Smbus>) -> Vec<Box<dyn Device>> {
    let mut out: Vec<Box<dyn Device>> = Vec::new();
    for addr in 0x58..=0x5Fu8 {
        if is_vengeance_pro(bus, addr) {
            let slot = out.len() + 1;
            out.push(Box::new(VengeancePro {
                bus: bus.clone(),
                addr,
                name: format!("Corsair Vengeance RGB Pro #{slot}"),
                // LEDs sit side by side along the top edge of the stick
                positions: (0..LEDS)
                    .map(|i| (i as f32 / (LEDS - 1) as f32, 0.5))
                    .collect(),
                last: Vec::new(),
                last_send: None,
            }));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    out
}

impl Device for VengeancePro {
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
        if colors == self.last.as_slice() {
            return Ok(());
        }
        if self.last_send.is_some_and(|t| t.elapsed() < MIN_INTERVAL) {
            return Ok(()); // picked up on the next pass
        }
        let addr = self.addr;
        self.bus.locked(|b| {
            b.write_byte_data(addr, 0x26, 0x02)?;
            std::thread::sleep(Duration::from_millis(1));
            b.write_byte_data(addr, 0x21, 0x00)?;
            std::thread::sleep(Duration::from_millis(1));
            for c in colors.iter().take(LEDS) {
                b.write_byte_data(addr, REG_COMMAND, c.r)?;
                b.write_byte_data(addr, REG_COMMAND, c.g)?;
                b.write_byte_data(addr, REG_COMMAND, c.b)?;
                b.write_byte_data(addr, REG_COMMAND, 0xFF)?;
            }
            b.write_byte_data(addr, 0x82, 0x02)
        })?;
        self.last_send = Some(Instant::now());
        self.last.clear();
        self.last.extend_from_slice(colors);
        Ok(())
    }
}
