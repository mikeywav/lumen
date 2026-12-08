//! Color themes (palettes only). Used by Stripe Wave, Theme Wave, Starlight
//! and Comet.

use crate::effects::Rgb;

pub struct Theme {
    pub id: &'static str,
    /// Proper name, same in every language. The description comes from i18n ("theme.<id>.desc").
    pub name: &'static str,
    pub colors: &'static [Rgb],
}

const fn c(hex: u32) -> Rgb {
    Rgb::new((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const THEMES: &[Theme] = &[
    Theme {
        id: "neon_tokyo",
        name: "Neon Tokyo",
        colors: &[c(0xff2bd6), c(0x7a3cff), c(0x00e5ff)],
    },
    Theme {
        id: "sakura",
        name: "Sakura",
        colors: &[c(0xffb7d5), c(0xff5fa8), c(0xfff0f6), c(0xe0559a)],
    },
    Theme {
        id: "mecha",
        name: "Mecha Unit",
        colors: &[c(0x6b2fbf), c(0x38ff6a), c(0xff8a00)],
    },
    Theme {
        id: "flame",
        name: "Flame Breathing",
        colors: &[c(0xff2a00), c(0xff7b00), c(0xffd000)],
    },
    Theme {
        id: "water",
        name: "Water Breathing",
        colors: &[c(0x0037ff), c(0x00b3ff), c(0xbff6ff)],
    },
    Theme {
        id: "thunder",
        name: "Thunderclap",
        colors: &[c(0xffe600), c(0xfff7a8), c(0xff9d00)],
    },
    Theme {
        id: "kitsune",
        name: "Kitsune",
        colors: &[c(0xff6a00), c(0xffffff), c(0xd4001a)],
    },
    Theme {
        id: "shinigami",
        name: "Shinigami",
        colors: &[c(0xff0033), c(0x1a0005), c(0xff4d6d)],
    },
    Theme {
        id: "galaxy",
        name: "Galaxy",
        colors: &[c(0x2b0aff), c(0xb100ff), c(0xff3cac), c(0x00d4ff)],
    },
    Theme {
        id: "vaporwave",
        name: "Vaporwave",
        colors: &[c(0xff71ce), c(0x01cdfe), c(0x05ffa1), c(0xb967ff)],
    },
    Theme {
        id: "aurora",
        name: "Aurora",
        colors: &[c(0x00ff9c), c(0x00c2ff), c(0x7b2cff)],
    },
    Theme {
        id: "matsuri",
        name: "Matsuri",
        colors: &[c(0xe60026), c(0xffb000), c(0x1b2a80)],
    },
    Theme {
        id: "lofi",
        name: "Lofi Night",
        colors: &[c(0x2d1b69), c(0xff6ec7), c(0x5b8cff)],
    },
    Theme {
        id: "cyber",
        name: "Cyber Glitch",
        colors: &[c(0xfcee0a), c(0x00f0ff), c(0xff003c)],
    },
    Theme {
        id: "candy",
        name: "Candy Party",
        colors: &[c(0xff8ad8), c(0x8ae9ff), c(0xfff27a), c(0xc79bff)],
    },
    Theme {
        id: "dragonfire",
        name: "Dragonfire",
        colors: &[c(0xff5e00), c(0xffb300), c(0x2b6bff)],
    },
    Theme {
        id: "midnight",
        name: "Midnight",
        colors: &[c(0x1a1aff), c(0x05005a), c(0x3a6bff)],
    },
];

pub const DEFAULT_THEME: &str = "neon_tokyo";

pub fn get(id: &str) -> &'static Theme {
    THEMES.iter().find(|t| t.id == id).unwrap_or(&THEMES[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_unique_and_palettes_filled() {
        for (i, a) in THEMES.iter().enumerate() {
            assert!(a.colors.len() >= 2, "{} hat zu wenige Farben", a.id);
            for b in &THEMES[i + 1..] {
                assert_ne!(a.id, b.id);
            }
        }
        assert_eq!(get("gibtsnicht").id, DEFAULT_THEME);
    }
}
