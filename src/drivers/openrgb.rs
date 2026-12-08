//! OpenRGB client: drives every device OpenRGB knows (~1000).
//!
//! OpenRGB runs in the background with its SDK server enabled (default port 6742).
//! lumen connects over TCP, reads the device list and then only sends colors
//! each frame.
//!
//! Protocol (publicly documented, all little endian, no padding):
//!   Header: "ORGB", device index (u32), packet id (u32), data size (u32)
//!   0    request device count
//!   1    request controller data
//!   40   negotiate protocol version
//!   50   set client name
//!   1050 update LEDs
//!   1100 switch device to direct/custom mode

use super::Device;
use crate::effects::Rgb;
use anyhow::{anyhow, Context, Result};
use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::rc::Rc;
use std::time::Duration;

const MAGIC: &[u8; 4] = b"ORGB";
const PKT_COUNT: u32 = 0;
const PKT_DATA: u32 = 1;
const PKT_VERSION: u32 = 40;
const PKT_NAME: u32 = 50;
const PKT_UPDATE_LEDS: u32 = 1050;
const PKT_CUSTOM_MODE: u32 = 1100;
/// Highest protocol version whose data format lumen understands
const CLIENT_VERSION: u32 = 3;

/// Device types as defined by OpenRGB
pub const TYPE_MOTHERBOARD: i32 = 0;

// Connection

pub struct Conn {
    stream: TcpStream,
    version: u32,
}

impl Conn {
    pub fn connect(port: u16) -> Result<Conn> {
        let addr: SocketAddr = ([127, 0, 0, 1], port).into();
        let stream = TcpStream::connect_timeout(&addr, Duration::from_millis(250))?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        let mut conn = Conn { stream, version: 0 };

        conn.send(0, PKT_NAME, b"lumen\0")?;
        conn.send(0, PKT_VERSION, &CLIENT_VERSION.to_le_bytes())?;
        // very old servers (protocol 0) don't answer the version request
        conn.version = match conn.recv(PKT_VERSION) {
            Ok(body) if body.len() >= 4 => {
                u32::from_le_bytes(body[..4].try_into().unwrap()).min(CLIENT_VERSION)
            }
            _ => 0,
        };
        Ok(conn)
    }

    fn send(&mut self, dev: u32, id: u32, data: &[u8]) -> Result<()> {
        let mut pkt = Vec::with_capacity(16 + data.len());
        pkt.extend_from_slice(MAGIC);
        pkt.extend_from_slice(&dev.to_le_bytes());
        pkt.extend_from_slice(&id.to_le_bytes());
        pkt.extend_from_slice(&(data.len() as u32).to_le_bytes());
        pkt.extend_from_slice(data);
        self.stream.write_all(&pkt)?;
        Ok(())
    }

    /// Reads packets until one with the wanted id arrives (others, like
    /// "device list changed", are skipped).
    fn recv(&mut self, want: u32) -> Result<Vec<u8>> {
        for _ in 0..32 {
            let mut head = [0u8; 16];
            self.stream.read_exact(&mut head)?;
            if &head[0..4] != MAGIC {
                return Err(anyhow!("invalid response from OpenRGB"));
            }
            let id = u32::from_le_bytes(head[8..12].try_into().unwrap());
            let size = u32::from_le_bytes(head[12..16].try_into().unwrap()) as usize;
            if size > 16 * 1024 * 1024 {
                return Err(anyhow!("response from OpenRGB too large"));
            }
            let mut body = vec![0u8; size];
            self.stream.read_exact(&mut body)?;
            if id == want {
                return Ok(body);
            }
        }
        Err(anyhow!("no matching response from OpenRGB"))
    }

    fn count(&mut self) -> Result<u32> {
        self.send(0, PKT_COUNT, &[])?;
        let b = self.recv(PKT_COUNT)?;
        Ok(u32::from_le_bytes(
            b.get(..4).context("leere Antwort")?.try_into().unwrap(),
        ))
    }

    fn controller(&mut self, idx: u32) -> Result<Controller> {
        let req = if self.version >= 1 {
            self.version.to_le_bytes().to_vec()
        } else {
            Vec::new()
        };
        self.send(idx, PKT_DATA, &req)?;
        let body = self.recv(PKT_DATA)?;
        parse_controller(&body, self.version)
    }

    fn set_custom_mode(&mut self, idx: u32) -> Result<()> {
        self.send(idx, PKT_CUSTOM_MODE, &[])
    }

    fn update_leds(&mut self, idx: u32, colors: &[Rgb], buf: &mut Vec<u8>) -> Result<()> {
        // layout: total size (u32), count (u16), then R, G, B, 0 each
        let size = 4 + 2 + colors.len() * 4;
        buf.clear();
        buf.extend_from_slice(&(size as u32).to_le_bytes());
        buf.extend_from_slice(&(colors.len() as u16).to_le_bytes());
        for c in colors {
            buf.extend_from_slice(&[c.r, c.g, c.b, 0]);
        }
        let data = std::mem::take(buf);
        let r = self.send(idx, PKT_UPDATE_LEDS, &data);
        *buf = data;
        r
    }
}

// Reading controller data

struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|&e| e <= self.b.len())
            .ok_or_else(|| anyhow!("controller data too short"))?;
        let s = &self.b[self.pos..end];
        self.pos = end;
        Ok(s)
    }
    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> Result<i32> {
        Ok(self.u32()? as i32)
    }
    fn string(&mut self) -> Result<String> {
        let n = self.u16()? as usize;
        let raw = self.take(n)?;
        let raw = raw.split(|&c| c == 0).next().unwrap_or(&[]);
        Ok(String::from_utf8_lossy(raw).trim().to_string())
    }
    fn skip(&mut self, n: usize) -> Result<()> {
        self.take(n).map(|_| ())
    }
}

#[derive(Debug, Clone)]
pub struct Zone {
    pub name: String,
    pub leds: usize,
    /// Matrix (height, width, LED index per cell; 0xFFFFFFFF = empty)
    pub matrix: Option<(usize, usize, Vec<u32>)>,
}

#[derive(Debug, Clone)]
pub struct Controller {
    pub kind: i32,
    pub name: String,
    pub vendor: String,
    pub zones: Vec<Zone>,
    pub led_count: usize,
}

pub fn parse_controller(body: &[u8], version: u32) -> Result<Controller> {
    let mut r = Reader { b: body, pos: 0 };
    let _size = r.u32()?;
    let kind = r.i32()?;
    let name = r.string()?;
    let vendor = if version >= 1 {
        r.string()?
    } else {
        String::new()
    };
    let _desc = r.string()?;
    let _ver = r.string()?;
    let _serial = r.string()?;
    let _location = r.string()?;

    let num_modes = r.u16()?;
    let _active = r.i32()?;
    for _ in 0..num_modes {
        let _mode_name = r.string()?;
        // value, flags, speed_min, speed_max
        r.skip(4 * 4)?;
        if version >= 3 {
            r.skip(4 * 2)?; // brightness_min, brightness_max
        }
        // colors_min, colors_max, speed
        r.skip(4 * 3)?;
        if version >= 3 {
            r.skip(4)?; // brightness
        }
        // direction, color_mode
        r.skip(4 * 2)?;
        let n = r.u16()? as usize;
        r.skip(n * 4)?;
    }

    let num_zones = r.u16()?;
    let mut zones = Vec::with_capacity(num_zones as usize);
    for _ in 0..num_zones {
        let zname = r.string()?;
        let _ztype = r.i32()?;
        let _min = r.u32()?;
        let _max = r.u32()?;
        let leds = r.u32()? as usize;
        let matrix_len = r.u16()? as usize;
        let matrix = if matrix_len > 0 {
            let h = r.u32()? as usize;
            let w = r.u32()? as usize;
            let cells = (matrix_len.saturating_sub(8)) / 4;
            let mut map = Vec::with_capacity(cells);
            for _ in 0..cells {
                map.push(r.u32()?);
            }
            if h * w == map.len() && h > 0 && w > 0 {
                Some((h, w, map))
            } else {
                None
            }
        } else {
            None
        };
        zones.push(Zone {
            name: zname,
            leds,
            matrix,
        });
    }

    let num_leds = r.u16()? as usize;
    // LED names aren't used, but we still have to read past them
    for _ in 0..num_leds {
        let _ = r.string()?;
        let _ = r.u32()?;
    }
    Ok(Controller {
        kind,
        name,
        vendor,
        zones,
        led_count: num_leds,
    })
}

/// Works out LED positions (0..1) from the zones. Matrix zones (keyboards) get
/// their real 2D layout, everything else is lined up side by side.
pub fn positions(c: &Controller) -> Vec<(f32, f32)> {
    let mut pos = vec![(0.5f32, 0.5f32); c.led_count];
    let mut base = 0usize;
    let nz = c.zones.len().max(1);
    for (zi, z) in c.zones.iter().enumerate() {
        let y_zone = if nz > 1 {
            zi as f32 / (nz - 1) as f32
        } else {
            0.5
        };
        match &z.matrix {
            Some((h, w, map)) => {
                for row in 0..*h {
                    for col in 0..*w {
                        let led = map[row * w + col];
                        if led == u32::MAX {
                            continue;
                        }
                        let i = led as usize;
                        if i < pos.len() {
                            let x = if *w > 1 {
                                col as f32 / (*w - 1) as f32
                            } else {
                                0.5
                            };
                            let y = if *h > 1 {
                                row as f32 / (*h - 1) as f32
                            } else {
                                0.5
                            };
                            pos[i] = (x, y);
                        }
                    }
                }
            }
            None => {
                for k in 0..z.leds {
                    if base + k < pos.len() {
                        let x = if z.leds > 1 {
                            k as f32 / (z.leds - 1) as f32
                        } else {
                            0.5
                        };
                        pos[base + k] = (x, y_zone);
                    }
                }
            }
        }
        base += z.leds;
    }
    pos
}

// Device

pub struct OpenRgbDevice {
    conn: Rc<RefCell<Conn>>,
    idx: u32,
    name: String,
    positions: Vec<(f32, f32)>,
    last: Vec<Rgb>,
    buf: Vec<u8>,
}

impl Device for OpenRgbDevice {
    fn name(&self) -> &str {
        &self.name
    }
    fn positions(&self) -> &[(f32, f32)] {
        &self.positions
    }

    fn invalidate(&mut self) {
        self.last.clear();
    }

    fn via_openrgb(&self) -> bool {
        true
    }
    fn set_colors(&mut self, colors: &[Rgb]) -> Result<()> {
        if colors == self.last.as_slice() {
            return Ok(());
        }
        self.conn
            .borrow_mut()
            .update_leds(self.idx, colors, &mut self.buf)?;
        self.last.clear();
        self.last.extend_from_slice(colors);
        Ok(())
    }
}

/// Whether an OpenRGB server is reachable (quick, doesn't read devices).
pub fn server_available(port: u16) -> bool {
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    TcpStream::connect_timeout(&addr, Duration::from_millis(150)).is_ok()
}

/// Number of devices OpenRGB currently reports (None = server not reachable).
/// OpenRGB keeps scanning for a while after it starts, so this gets polled
/// to pick up new devices.
pub fn controller_count(port: u16) -> Option<u32> {
    if !server_available(port) {
        return None;
    }
    Conn::connect(port).ok()?.count().ok()
}

/// `skip`: devices lumen already drives itself are left out.
pub fn discover(port: u16, skip: impl Fn(&Controller) -> bool) -> Vec<Box<dyn Device>> {
    let mut out: Vec<Box<dyn Device>> = Vec::new();
    let mut conn = match Conn::connect(port) {
        Ok(c) => c,
        Err(_) => return out, // OpenRGB isn't running: not an error, just nothing to do
    };
    let count = match conn.count() {
        Ok(n) => n,
        Err(e) => {
            crate::log!("OpenRGB: couldn't read device list ({e:#})");
            return out;
        }
    };
    crate::log!(
        "OpenRGB connected (protocol {}), {count} device(s) reported",
        conn.version
    );
    let mut found = Vec::new();
    for idx in 0..count {
        match conn.controller(idx) {
            Ok(c) if c.led_count == 0 => {}
            Ok(c) if skip(&c) => {
                crate::log!("  OpenRGB: skipped {} (lumen drives it itself)", c.name)
            }
            Ok(c) => found.push((idx, c)),
            Err(e) => crate::log!("  OpenRGB: couldn't read device {idx} ({e:#})"),
        }
    }
    for (idx, _) in &found {
        let _ = conn.set_custom_mode(*idx);
    }
    let conn = Rc::new(RefCell::new(conn));
    for (idx, c) in found {
        out.push(Box::new(OpenRgbDevice {
            conn: conn.clone(),
            idx,
            name: c.name.clone(),
            positions: positions(&c),
            last: Vec::new(),
            buf: Vec::new(),
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &mut Vec<u8>, text: &str) {
        v.extend_from_slice(&((text.len() + 1) as u16).to_le_bytes());
        v.extend_from_slice(text.as_bytes());
        v.push(0);
    }

    /// Builds a device in the OpenRGB wire format (version 3), the way the server sends it.
    fn sample(version: u32) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(&0u32.to_le_bytes()); // size (not checked)
        v.extend_from_slice(&5i32.to_le_bytes()); // type: keyboard
        s(&mut v, "Test Keyboard");
        if version >= 1 {
            s(&mut v, "ACME");
        }
        for t in ["desc", "1.0", "SN", "HID: /dev/x"] {
            s(&mut v, t);
        }
        v.extend_from_slice(&1u16.to_le_bytes()); // 1 mode
        v.extend_from_slice(&0i32.to_le_bytes()); // active mode
        s(&mut v, "Direct");
        let fields = if version >= 3 {
            4 + 2 + 3 + 1 + 2
        } else {
            4 + 3 + 2
        };
        for _ in 0..fields {
            v.extend_from_slice(&0u32.to_le_bytes());
        }
        v.extend_from_slice(&1u16.to_le_bytes()); // 1 mode color
        v.extend_from_slice(&[1, 2, 3, 0]);
        // 2 zones: 2x2 matrix with one gap (3 LEDs) + a strip with 2 LEDs
        v.extend_from_slice(&2u16.to_le_bytes());
        s(&mut v, "Keys");
        v.extend_from_slice(&2i32.to_le_bytes());
        for n in [3u32, 3, 3] {
            v.extend_from_slice(&n.to_le_bytes());
        }
        v.extend_from_slice(&((8 + 4 * 4) as u16).to_le_bytes());
        v.extend_from_slice(&2u32.to_le_bytes());
        v.extend_from_slice(&2u32.to_le_bytes());
        for m in [0u32, 1, u32::MAX, 2] {
            v.extend_from_slice(&m.to_le_bytes());
        }
        s(&mut v, "Underglow");
        v.extend_from_slice(&1i32.to_le_bytes());
        for n in [2u32, 2, 2] {
            v.extend_from_slice(&n.to_le_bytes());
        }
        v.extend_from_slice(&0u16.to_le_bytes());
        // 5 LEDs
        v.extend_from_slice(&5u16.to_le_bytes());
        for i in 0..5u32 {
            s(&mut v, &format!("LED {i}"));
            v.extend_from_slice(&i.to_le_bytes());
        }
        v.extend_from_slice(&5u16.to_le_bytes());
        for _ in 0..5 {
            v.extend_from_slice(&[0, 0, 0, 0]);
        }
        v
    }

    #[test]
    fn parses_v3_and_v0() {
        for ver in [0, 1, 3] {
            let c = parse_controller(&sample(ver), ver).unwrap();
            assert_eq!(c.name, "Test Keyboard");
            assert_eq!(c.led_count, 5);
            assert_eq!(c.zones.len(), 2);
            assert!(c.zones[0].matrix.is_some());
            assert_eq!(c.vendor, if ver >= 1 { "ACME" } else { "" });
        }
    }

    #[test]
    fn positions_from_matrix_and_strip() {
        let c = parse_controller(&sample(3), 3).unwrap();
        let p = positions(&c);
        assert_eq!(p[0], (0.0, 0.0));
        assert_eq!(p[1], (1.0, 0.0));
        assert_eq!(p[2], (1.0, 1.0)); // gap bottom left
        assert_eq!(p[3], (0.0, 1.0)); // strip, 2nd zone
        assert_eq!(p[4], (1.0, 1.0));
    }

    #[test]
    fn truncated_data_is_error() {
        let d = sample(3);
        assert!(parse_controller(&d[..d.len() / 2], 3).is_err());
    }

    #[test]
    fn update_packet_layout() {
        // fake local server checks the LED packet that gets sent
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut got = Vec::new();
            let mut buf = [0u8; 256];
            // read name + version request, answer with version 3
            let mut head = [0u8; 16];
            sock.read_exact(&mut head).unwrap(); // name
            let mut name = vec![0u8; u32::from_le_bytes(head[12..16].try_into().unwrap()) as usize];
            sock.read_exact(&mut name).unwrap();
            sock.read_exact(&mut head).unwrap(); // version
            let mut ver = [0u8; 4];
            sock.read_exact(&mut ver).unwrap();
            let mut reply = b"ORGB".to_vec();
            reply.extend_from_slice(&0u32.to_le_bytes());
            reply.extend_from_slice(&PKT_VERSION.to_le_bytes());
            reply.extend_from_slice(&4u32.to_le_bytes());
            reply.extend_from_slice(&4u32.to_le_bytes()); // server supports version 4
            sock.write_all(&reply).unwrap();
            let n = sock.read(&mut buf).unwrap();
            got.extend_from_slice(&buf[..n]);
            (name, got)
        });
        let mut conn = Conn::connect(port).unwrap();
        assert_eq!(conn.version, 3, "lumen nimmt die kleinere Version");
        let mut b = Vec::new();
        conn.update_leds(7, &[Rgb::new(10, 20, 30), Rgb::new(40, 50, 60)], &mut b)
            .unwrap();
        let (name, got) = server.join().unwrap();
        assert_eq!(name, b"lumen\0");
        assert_eq!(&got[0..4], b"ORGB");
        assert_eq!(u32::from_le_bytes(got[4..8].try_into().unwrap()), 7);
        assert_eq!(
            u32::from_le_bytes(got[8..12].try_into().unwrap()),
            PKT_UPDATE_LEDS
        );
        assert_eq!(u32::from_le_bytes(got[12..16].try_into().unwrap()), 14);
        assert_eq!(u32::from_le_bytes(got[16..20].try_into().unwrap()), 14);
        assert_eq!(u16::from_le_bytes(got[20..22].try_into().unwrap()), 2);
        assert_eq!(&got[22..30], &[10, 20, 30, 0, 40, 50, 60, 0]);
    }
}
