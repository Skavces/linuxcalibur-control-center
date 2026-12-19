use std::fmt;
use std::str::FromStr;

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

impl FromStr for Level {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, String> {
        value
            .parse::<u8>()
            .ok()
            .filter(|&level| level <= 2)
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
    pub const MAX: u8 = 8;
}

impl FromStr for Effect {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, String> {
        value
            .parse::<u8>()
            .ok()
            .filter(|&effect| effect <= Self::MAX)
            .map(Self)
            .ok_or_else(|| format!("invalid effect {value:?}, expected 0-{}", Self::MAX))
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
        Ok(Self {
            zone: required(0)?.parse()?,
            color: required(1)?.parse()?,
            level: required(2)?.parse()?,
            effect: required(3)?.parse()?,
        })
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
