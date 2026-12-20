use std::fmt;
use std::str::FromStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerMode {
    Performance = 0,
    Game = 1,
    Office = 2,
}

impl PowerMode {
    pub const ALL: [Self; 3] = [Self::Office, Self::Game, Self::Performance];

    pub fn name(self) -> &'static str {
        match self {
            Self::Performance => "performans",
            Self::Game => "oyun",
            Self::Office => "ofis",
        }
    }
}

impl FromStr for PowerMode {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, String> {
        let normalized = value.replace('İ', "i");
        Self::ALL
            .into_iter()
            .find(|mode| normalized.eq_ignore_ascii_case(mode.name()))
            .ok_or_else(|| {
                format!("invalid power mode {value:?}, expected ofis, oyun or performans")
            })
    }
}

impl fmt::Display for PowerMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Performance => "Yüksek Performans",
            Self::Game => "Oyun",
            Self::Office => "Ofis",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Keyboard,
    Key3,
    Key4,
    Key5,
    All,
    Bias,
    Logo,
}

impl Zone {
    pub fn codes(self) -> &'static [u32] {
        match self {
            Self::Keyboard => &[3, 4, 5],
            Self::Key3 => &[3],
            Self::Key4 => &[4],
            Self::Key5 => &[5],
            Self::All => &[6],
            Self::Bias => &[7],
            Self::Logo => &[8],
        }
    }
}

impl FromStr for Zone {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, String> {
        match value {
            "kbd" => Ok(Self::Keyboard),
            "3" => Ok(Self::Key3),
            "4" => Ok(Self::Key4),
            "5" => Ok(Self::Key5),
            "all" | "6" => Ok(Self::All),
            "bias" | "7" => Ok(Self::Bias),
            "logo" | "8" => Ok(Self::Logo),
            _ => Err(format!(
                "invalid zone {value:?}, expected all|kbd|bias|logo|3-8"
            )),
        }
    }
}

impl fmt::Display for Zone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Keyboard => "kbd",
            Self::Key3 => "3",
            Self::Key4 => "4",
            Self::Key5 => "5",
            Self::All => "all",
            Self::Bias => "bias",
            Self::Logo => "logo",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(u32);

impl Rgb {
    pub fn from_channels([r, g, b]: [u8; 3]) -> Self {
        Self(u32::from_be_bytes([0, r, g, b]))
    }

    pub fn channels(self) -> [u8; 3] {
        let [_, r, g, b] = self.0.to_be_bytes();
        [r, g, b]
    }

    pub fn adjust(&mut self, channel: usize, delta: i8) {
        let mut rgb = self.channels();
        rgb[channel] = rgb[channel].saturating_add_signed(delta);
        let [r, g, b] = rgb;
        self.0 = u32::from_be_bytes([0, r, g, b]);
    }
}

impl FromStr for Rgb {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, String> {
        if value.len() != 6 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(format!(
                "invalid color {value:?}, expected six hex digits (RRGGBB)"
            ));
        }
        u32::from_str_radix(value, 16)
            .map(Self)
            .map_err(|error| format!("invalid color {value:?}: {error}"))
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:06X}", self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level(u8);

impl Level {
    pub const MIN: Self = Self(0);
    pub fn number(self) -> u8 {
        self.0
    }
    pub const MAX: u8 = 2;
    pub fn adjust(&mut self, delta: i8) {
        self.0 = self.0.saturating_add_signed(delta).min(Self::MAX);
    }

    pub fn for_effect(self, effect: Effect) -> Self {
        if effect.is_off() { Self::MIN } else { self }
    }
}

impl FromStr for Level {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, String> {
        value
            .parse::<u8>()
            .ok()
            .filter(|&level| level <= Self::MAX)
            .map(Self)
            .ok_or_else(|| format!("invalid level {value:?}, expected 0-2"))
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effect(u8);

impl Effect {
    pub const OFF: Self = Self(0);
    const STATIC: Self = Self(1);
    const ALL: [(Self, &'static str); 5] = [
        (Self::OFF, "Kapalı"),
        (Self::STATIC, "Statik"),
        (Self(3), "Nefes"),
        (Self(6), "Renkli döngü"),
        (Self(7), "Dinamik ışık"),
    ];
    pub const ACTIVE_COUNT: usize = Self::ALL.len() - 1;

    pub fn is_off(self) -> bool {
        self == Self::OFF
    }

    pub fn active() -> &'static [(Self, &'static str)] {
        &Self::ALL[1..]
    }

    pub fn codes() -> String {
        Self::ALL.map(|(effect, _)| effect.to_string()).join(", ")
    }

    pub fn number(self) -> u8 {
        self.0
    }
}

impl FromStr for Effect {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, String> {
        value
            .parse::<u8>()
            .ok()
            .filter(|_| value.len() == 1)
            .and_then(|code| Self::ALL.iter().find(|(effect, _)| effect.number() == code))
            .map(|&(effect, _)| effect)
            .ok_or_else(|| format!("invalid effect {value:?}, expected {}", Self::codes()))
    }
}

impl fmt::Display for Effect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LedSettings {
    pub zone: Zone,
    pub color: Rgb,
    pub level: Level,
    pub effect: Effect,
}

impl LedSettings {
    pub fn from_fields<'a>(
        fields: impl IntoIterator<Item = Result<(&'a str, &'a str), String>>,
    ) -> Result<Self, String> {
        let keys = ["zone", "color", "level", "effect"];
        let mut values = [None; 4];
        for field in fields {
            let (key, value) = field?;
            let index = keys
                .iter()
                .position(|&known| known == key)
                .ok_or_else(|| format!("unknown LED setting {key:?}"))?;
            if values[index].replace(value).is_some() {
                return Err(format!("duplicate LED setting {key:?}"));
            }
        }
        let required = |index: usize| {
            values[index].ok_or_else(|| format!("missing LED setting {:?}", keys[index]))
        };
        let mut settings = Self {
            zone: required(0)?.parse()?,
            color: required(1)?.parse()?,
            level: required(2)?.parse()?,
            effect: required(3)?.parse()?,
        };
        settings.level = settings.level.for_effect(settings.effect);
        Ok(settings)
    }

    pub fn packed_color(self) -> u32 {
        u32::from(self.effect.0) << 28 | u32::from(self.level.0) << 24 | self.color.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub cpu_c: u32,
    pub gpu_c: u32,
    pub cpu_rpm: u32,
    pub gpu_rpm: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keyboard {
    pub colors: [Rgb; 3],
    pub level: Level,
    pub effect: Effect,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            colors: [Rgb(0xff0000), Rgb(0x00ff00), Rgb(0x0000ff)],
            level: Level(Level::MAX),
            effect: Effect::STATIC,
        }
    }
}

impl Keyboard {
    pub const ZONES: [(Zone, &'static str); 3] = [
        (Zone::Key5, "Sol"),
        (Zone::Key4, "Orta"),
        (Zone::Key3, "Sağ"),
    ];

    pub fn settings(self) -> impl Iterator<Item = (&'static str, LedSettings)> {
        Self::ZONES
            .into_iter()
            .zip(self.colors)
            .map(move |((zone, name), color)| {
                (
                    name,
                    LedSettings {
                        zone,
                        color,
                        level: self.level,
                        effect: self.effect,
                    },
                )
            })
    }
}

impl From<LedSettings> for Keyboard {
    fn from(led: LedSettings) -> Self {
        let mut keyboard = Self::default();
        if matches!(led.zone, Zone::Bias | Zone::Logo) {
            return keyboard;
        }
        keyboard.level = led.level;
        keyboard.effect = led.effect;
        for ((zone, _), color) in Self::ZONES.into_iter().zip(&mut keyboard.colors) {
            if matches!(led.zone, Zone::Keyboard | Zone::All) || zone == led.zone {
                *color = led.color;
            }
        }
        keyboard
    }
}
