//! Effect engine. No external dependencies so it can be tested on its own.
//!
//! Every effect is a function of (time, LED position, optional screen) -> color.
//! Positions are normalized to 0.0..=1.0.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const BLACK: Rgb = Rgb { r: 0, g: 0, b: 0 };

    pub const fn new(r: u8, g: u8, b: u8) -> Rgb {
        Rgb { r, g, b }
    }

    /// Accepts "#ff00aa" or "ff00aa".
    pub fn from_hex(s: &str) -> Option<Rgb> {
        let s = s.trim().trim_start_matches('#');
        if s.len() != 6 {
            return None;
        }
        let v = u32::from_str_radix(s, 16).ok()?;
        Some(Rgb {
            r: (v >> 16) as u8,
            g: (v >> 8) as u8,
            b: v as u8,
        })
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub fn scale(self, f: f32) -> Rgb {
        let f = f.clamp(0.0, 1.0);
        Rgb {
            r: (self.r as f32 * f).round() as u8,
            g: (self.g as f32 * f).round() as u8,
            b: (self.b as f32 * f).round() as u8,
        }
    }

    pub fn lerp(self, o: Rgb, t: f32) -> Rgb {
        let t = t.clamp(0.0, 1.0);
        let l = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Rgb {
            r: l(self.r, o.r),
            g: l(self.g, o.g),
            b: l(self.b, o.b),
        }
    }
}

/// HSV -> RGB. h in degrees (wraps), s and v in 0..=1.
pub fn hsv(h: f32, s: f32, v: f32) -> Rgb {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let to = |f: f32| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Rgb {
        r: to(r),
        g: to(g),
        b: to(b),
    }
}

/// Smoothstep between a and b.
fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    if a == b {
        return if x < a { 0.0 } else { 1.0 };
    }
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Deterministic pseudo random 0..1 (same input, same value).
fn hash(a: f32, b: f32, c: f32) -> f32 {
    let mut h = (a * 7919.0) as i32 as u32;
    h ^= ((b * 104_729.0) as i32 as u32).wrapping_mul(0x9E37_79B9);
    h ^= ((c * 15_485_863.0) as i32 as u32).wrapping_mul(0x85EB_CA6B);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    (h & 0x00FF_FFFF) as f32 / 0x00FF_FFFF as f32
}

/// Color from a palette, cycling with smooth blending. Any u works.
pub fn palette_at(colors: &[Rgb], u: f32) -> Rgb {
    match colors.len() {
        0 => Rgb::BLACK,
        1 => colors[0],
        n => {
            let p = u.rem_euclid(1.0) * n as f32;
            let i = p.floor() as usize % n;
            colors[i].lerp(colors[(i + 1) % n], p.fract())
        }
    }
}

/// Heavily downscaled, smoothed screen image (for Screen Ambience).
#[derive(Clone, Debug, Default)]
pub struct ScreenGrid {
    pub w: usize,
    pub h: usize,
    /// Row by row, starting top left
    pub px: Vec<[f32; 3]>,
}

impl ScreenGrid {
    pub fn sample(&self, x: f32, y: f32) -> Rgb {
        if self.w == 0 || self.h == 0 || self.px.len() < self.w * self.h {
            return Rgb::BLACK;
        }
        let cx = ((x.clamp(0.0, 1.0) * self.w as f32) as usize).min(self.w - 1);
        let cy = ((y.clamp(0.0, 1.0) * self.h as f32) as usize).min(self.h - 1);
        let [r, g, b] = self.px[cy * self.w + cx];
        Rgb::new(r as u8, g as u8, b as u8)
    }
}

/// How a layer in the LED Studio is combined with the ones below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    /// Layer covers everything below (dark parts too)
    Normal,
    /// Colors are added (gets brighter)
    Add,
    /// Brighter channel wins
    Lighten,
    /// Multiplied, works well as a mask
    Multiply,
}

impl Blend {
    pub const ALL: [Blend; 4] = [Blend::Normal, Blend::Add, Blend::Lighten, Blend::Multiply];

    pub fn id(self) -> &'static str {
        match self {
            Blend::Normal => "normal",
            Blend::Add => "add",
            Blend::Lighten => "lighten",
            Blend::Multiply => "multiply",
        }
    }

    pub fn from_id(s: &str) -> Blend {
        Blend::ALL
            .into_iter()
            .find(|b| b.id() == s)
            .unwrap_or(Blend::Normal)
    }

    fn apply(self, below: f32, above: f32) -> f32 {
        match self {
            Blend::Normal => above,
            Blend::Add => (below + above).min(255.0),
            Blend::Lighten => below.max(above),
            Blend::Multiply => below * above / 255.0,
        }
    }
}

/// A layer in the LED Studio.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub effect: Effect,
    pub blend: Blend,
    pub opacity: f32,
    /// Range on the LED strip (0..1), the layer does nothing outside of it
    pub start: f32,
    pub end: f32,
    pub reverse: bool,
}

/// Everything an effect needs to know per frame.
pub struct Ctx<'a> {
    pub t: f32,
    pub screen: Option<&'a ScreenGrid>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Off,
    Static {
        color: Rgb,
    },
    Breathing {
        color: Rgb,
        speed: f32,
    },
    /// All LEDs cycle through the spectrum together.
    Spectrum {
        speed: f32,
    },
    /// Rainbow moving across the LEDs.
    RainbowWave {
        speed: f32,
        width: f32,
    },
    /// Left to right gradient.
    Gradient {
        from: Rgb,
        to: Rgb,
    },
    /// Bright stripes and dark gaps moving through as a wave.
    Stripes {
        colors: Vec<Rgb>,
        bands: f32,
        duty: f32,
        softness: f32,
        speed: f32,
    },
    /// Theme palette flowing across the LEDs.
    ThemeWave {
        colors: Vec<Rgb>,
        speed: f32,
        width: f32,
    },
    /// Random LEDs flashing like stars.
    Twinkle {
        colors: Vec<Rgb>,
        speed: f32,
        density: f32,
    },
    /// A dot with a tail running in circles.
    Comet {
        colors: Vec<Rgb>,
        speed: f32,
        tail: f32,
    },
    /// Takes its colors from the screen.
    Ambience {
        saturation: f32,
    },
    /// Custom LED Studio effect: layers from bottom to top.
    Layers(Vec<Layer>),
}

impl Effect {
    /// Whether the effect changes over time.
    pub fn is_animated(&self) -> bool {
        match self {
            Effect::Off | Effect::Static { .. } | Effect::Gradient { .. } => false,
            Effect::Layers(l) => l.iter().any(|l| l.effect.is_animated()),
            _ => true,
        }
    }

    pub fn needs_screen(&self) -> bool {
        match self {
            Effect::Ambience { .. } => true,
            Effect::Layers(l) => l.iter().any(|l| l.effect.needs_screen()),
            _ => false,
        }
    }

    pub fn color_at(&self, ctx: &Ctx, x: f32, y: f32) -> Rgb {
        let t = ctx.t;
        match self {
            Effect::Off => Rgb::BLACK,
            Effect::Static { color } => *color,
            Effect::Breathing { color, speed } => {
                let phase = (t * speed * std::f32::consts::PI).sin() * 0.5 + 0.5;
                color.scale(0.05 + 0.95 * phase * phase)
            }
            Effect::Spectrum { speed } => hsv(t * speed * 60.0, 1.0, 1.0),
            Effect::RainbowWave { speed, width } => {
                let width = if *width <= 0.0 { 1.0 } else { *width };
                hsv((x / width) * 360.0 - t * speed * 120.0, 1.0, 1.0)
            }
            Effect::Gradient { from, to } => from.lerp(*to, x),
            Effect::Stripes {
                colors,
                bands,
                duty,
                softness,
                speed,
            } => {
                let pos = x * bands.max(0.1) - t * speed;
                let band = pos.floor();
                let p = pos - band; // 0..1 within one stripe
                let duty = duty.clamp(0.02, 0.98);
                let soft = (softness.clamp(0.0, 1.0) * duty.min(1.0 - duty)).max(0.001);
                // on from 0..duty, off after that, with soft edges
                let on = smoothstep(0.0, soft, p) * (1.0 - smoothstep(duty - soft, duty, p));
                let idx = (band as i64).rem_euclid(colors.len().max(1) as i64) as usize;
                colors.get(idx).copied().unwrap_or(Rgb::BLACK).scale(on)
            }
            Effect::ThemeWave {
                colors,
                speed,
                width,
            } => {
                let width = if *width <= 0.0 { 1.0 } else { *width };
                palette_at(colors, x / width - t * speed * 0.25)
            }
            Effect::Twinkle {
                colors,
                speed,
                density,
            } => {
                let rate = speed.max(0.05) * 1.5;
                let seed = hash(x, y, 1.0);
                let tt = t * rate + seed * 10.0;
                let cycle = tt.floor();
                let local = tt - cycle;
                let lit = hash(x, y, cycle) < density.clamp(0.0, 1.0);
                let base = palette_at(colors, seed).scale(0.06);
                if lit {
                    let env = (local * std::f32::consts::PI).sin().powi(3);
                    let c = palette_at(colors, hash(y, x, cycle));
                    base.lerp(c, env)
                } else {
                    base
                }
            }
            Effect::Comet {
                colors,
                speed,
                tail,
            } => {
                let head = (t * speed * 0.5).rem_euclid(1.0);
                let d = (head - x).rem_euclid(1.0); // distance behind the head
                let tail = tail.clamp(0.02, 1.0);
                let b = if d < tail {
                    (1.0 - d / tail).powi(2)
                } else {
                    0.0
                };
                palette_at(colors, x - t * speed * 0.1).scale(b)
            }
            Effect::Ambience { saturation } => match ctx.screen {
                Some(s) => boost(s.sample(x, y), *saturation),
                None => Rgb::BLACK,
            },
            Effect::Layers(layers) => {
                let mut acc = [0.0f32; 3];
                for l in layers {
                    let (a, b) = (l.start.min(l.end), l.start.max(l.end));
                    if x < a || x > b {
                        continue;
                    }
                    let mut lx = if b - a > 1e-4 { (x - a) / (b - a) } else { 0.5 };
                    if l.reverse {
                        lx = 1.0 - lx;
                    }
                    let c = l.effect.color_at(ctx, lx, y);
                    let o = l.opacity.clamp(0.0, 1.0);
                    for (i, v) in [c.r, c.g, c.b].into_iter().enumerate() {
                        let mixed = l.blend.apply(acc[i], v as f32);
                        acc[i] += (mixed - acc[i]) * o;
                    }
                }
                let to = |f: f32| f.round().clamp(0.0, 255.0) as u8;
                Rgb::new(to(acc[0]), to(acc[1]), to(acc[2]))
            }
        }
    }
}

/// Boosts saturation so screen colors look punchy on LEDs.
fn boost(c: Rgb, amount: f32) -> Rgb {
    let (r, g, b) = (c.r as f32, c.g as f32, c.b as f32);
    let l = 0.299 * r + 0.587 * g + 0.114 * b;
    let k = 1.0 + amount.clamp(0.0, 2.0);
    let f = |v: f32| (l + (v - l) * k).clamp(0.0, 255.0) as u8;
    Rgb::new(f(r), f(g), f(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(t: f32) -> Ctx<'static> {
        Ctx { t, screen: None }
    }

    #[test]
    fn hex_roundtrip() {
        assert_eq!(Rgb::from_hex("#ff00aa"), Some(Rgb::new(255, 0, 170)));
        assert_eq!(Rgb::new(255, 0, 170).to_hex(), "#ff00aa");
        assert_eq!(Rgb::from_hex("#fff"), None);
    }

    #[test]
    fn hsv_primaries() {
        assert_eq!(hsv(0.0, 1.0, 1.0), Rgb::new(255, 0, 0));
        assert_eq!(hsv(120.0, 1.0, 1.0), Rgb::new(0, 255, 0));
        assert_eq!(hsv(-120.0, 1.0, 1.0), hsv(240.0, 1.0, 1.0));
    }

    #[test]
    fn stripes_have_on_and_off() {
        let e = Effect::Stripes {
            colors: vec![Rgb::new(0, 0, 255)],
            bands: 3.0,
            duty: 0.5,
            softness: 0.2,
            speed: 0.5,
        };
        let vals: Vec<Rgb> = (0..60)
            .map(|i| e.color_at(&ctx(0.3), i as f32 / 59.0, 0.5))
            .collect();
        assert!(vals.iter().any(|c| c.b > 200), "es gibt helle Streifen");
        assert!(vals.iter().any(|c| c.b < 10), "there are dark gaps");
        // the wave moves
        let later: Vec<Rgb> = (0..60)
            .map(|i| e.color_at(&ctx(0.8), i as f32 / 59.0, 0.5))
            .collect();
        assert_ne!(vals, later);
    }

    #[test]
    fn palette_wraps() {
        let p = [Rgb::new(255, 0, 0), Rgb::new(0, 0, 255)];
        assert_eq!(palette_at(&p, 0.0), p[0]);
        assert_eq!(palette_at(&p, 1.0), p[0]);
        assert_eq!(palette_at(&p, 0.5), p[1]);
    }

    #[test]
    fn twinkle_and_comet_in_range() {
        let pal = vec![Rgb::new(255, 100, 200), Rgb::new(100, 200, 255)];
        let tw = Effect::Twinkle {
            colors: pal.clone(),
            speed: 1.0,
            density: 0.3,
        };
        let co = Effect::Comet {
            colors: pal,
            speed: 1.0,
            tail: 0.3,
        };
        let mut lit = 0;
        for i in 0..100 {
            let x = i as f32 / 99.0;
            if tw.color_at(&ctx(2.0), x, 0.5).r > 100 {
                lit += 1;
            }
            let _ = co.color_at(&ctx(2.0), x, 0.5);
        }
        assert!(lit > 0 && lit < 100, "some but not all LEDs twinkle: {lit}");
    }

    #[test]
    fn ambience_samples_screen() {
        let grid = ScreenGrid {
            w: 2,
            h: 1,
            px: vec![[255.0, 0.0, 0.0], [0.0, 0.0, 255.0]],
        };
        let e = Effect::Ambience { saturation: 0.0 };
        let c = Ctx {
            t: 0.0,
            screen: Some(&grid),
        };
        assert_eq!(e.color_at(&c, 0.1, 0.5), Rgb::new(255, 0, 0));
        assert_eq!(e.color_at(&c, 0.9, 0.5), Rgb::new(0, 0, 255));
    }

    #[test]
    fn layers_blend_and_range() {
        let red = Effect::Static {
            color: Rgb::new(255, 0, 0),
        };
        let blue = Effect::Static {
            color: Rgb::new(0, 0, 255),
        };
        let layer = |effect: Effect, blend, start, end| Layer {
            effect,
            blend,
            opacity: 1.0,
            start,
            end,
            reverse: false,
        };
        // red everywhere, blue added only on the right half
        let e = Effect::Layers(vec![
            layer(red.clone(), Blend::Normal, 0.0, 1.0),
            layer(blue, Blend::Add, 0.5, 1.0),
        ]);
        let c = ctx(0.0);
        assert_eq!(e.color_at(&c, 0.2, 0.5), Rgb::new(255, 0, 0));
        assert_eq!(e.color_at(&c, 0.8, 0.5), Rgb::new(255, 0, 255));
        // half opacity
        let half = Effect::Layers(vec![Layer {
            opacity: 0.5,
            ..layer(red, Blend::Normal, 0.0, 1.0)
        }]);
        assert_eq!(half.color_at(&c, 0.5, 0.5), Rgb::new(128, 0, 0));
        assert!(!e.is_animated());
    }

    #[test]
    fn static_not_animated() {
        assert!(!Effect::Static { color: Rgb::BLACK }.is_animated());
        assert!(Effect::Spectrum { speed: 1.0 }.is_animated());
    }
}
