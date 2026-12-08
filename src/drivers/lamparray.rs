//! Windows Dynamic Lighting (HID LampArray, Windows 11).
//!
//! Any device that speaks the HID LampArray standard is found and controlled
//! here, no vendor protocol needed. LED positions come straight from the device,
//! so wave effects move across the keys in the right physical order.

use super::Device;
use crate::effects::Rgb;
use anyhow::{Context, Result};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::Lights::LampArray;
use windows::UI::Color;

pub struct LampArrayDevice {
    name: String,
    array: LampArray,
    positions: Vec<(f32, f32)>,
    indices: Vec<i32>,
    // reused buffer so nothing gets allocated per frame
    buffer: Vec<Color>,
    warned_unavailable: bool,
    last: Vec<Rgb>,
}

pub fn discover() -> Result<Vec<Box<dyn Device>>> {
    let selector = LampArray::GetDeviceSelector()?;
    let infos = DeviceInformation::FindAllAsyncAqsFilter(&selector)?
        .get()
        .context("fetching device list")?;

    let mut out: Vec<Box<dyn Device>> = Vec::new();
    for i in 0..infos.Size()? {
        let info = infos.GetAt(i)?;
        let name = info.Name()?.to_string();
        match open(&info.Id()?, name.clone()) {
            Ok(dev) => out.push(Box::new(dev)),
            Err(e) => crate::log!("  {name}: couldn't open ({e:#})"),
        }
    }
    Ok(out)
}

fn open(id: &windows::core::HSTRING, name: String) -> Result<LampArrayDevice> {
    let array = LampArray::FromIdAsync(id)?.get()?;
    let _ = array.SetIsEnabled(true);

    let count = array.LampCount()?;
    let bbox = array.BoundingBox()?;
    let norm = |v: f32, max: f32| {
        if max > 0.0 {
            (v / max).clamp(0.0, 1.0)
        } else {
            0.5
        }
    };

    let mut positions = Vec::with_capacity(count as usize);
    for i in 0..count {
        let p = array.GetLampInfo(i)?.Position()?;
        positions.push((norm(p.X, bbox.X), norm(p.Y, bbox.Y)));
    }

    Ok(LampArrayDevice {
        name,
        array,
        indices: (0..count).collect(),
        buffer: vec![
            Color {
                A: 255,
                R: 0,
                G: 0,
                B: 0
            };
            count as usize
        ],
        positions,
        warned_unavailable: false,
        last: Vec::new(),
    })
}

impl Device for LampArrayDevice {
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
        // Windows only gives control to the app that's currently in charge
        // (see "Background light control" in the Windows settings).
        if !self.array.IsAvailable().unwrap_or(true) {
            if !self.warned_unavailable {
                crate::log!(
                    "{}: Windows gibt die Steuerung gerade einer anderen App.",
                    self.name
                );
                self.warned_unavailable = true;
            }
            return Ok(());
        }
        self.warned_unavailable = false;

        for (dst, c) in self.buffer.iter_mut().zip(colors) {
            *dst = Color {
                A: 255,
                R: c.r,
                G: c.g,
                B: c.b,
            };
        }
        self.array
            .SetColorsForIndices(&self.buffer, &self.indices)?;
        self.last.clear();
        self.last.extend_from_slice(colors);
        Ok(())
    }
}
