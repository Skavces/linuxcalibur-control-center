use crate::{model::Keyboard, state::State};
use std::{fs, io, io::Write, path::Path};

pub const MAX: usize = 12;
const FILE: &str = "presets";
const HEADER: &str = "presets-v1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    pub name: String,
    pub keyboard: Keyboard,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Presets(pub Vec<Preset>);

impl Default for Presets {
    fn default() -> Self {
        Self::parse(concat!(
            "presets-v1\n",
            "Tanım 1|FF0000|00FF00|0000FF|1|2\n",
            "Tanım 2|FFFFFF|FFFFFF|FFFFFF|1|2\n",
            "Tanım 3|8000FF|8000FF|8000FF|3|2\n",
        ))
        .expect("valid built-in presets")
    }
}

impl Presets {
    pub fn load(directory: &Path) -> Result<Self, String> {
        Ok(Self::read(directory)?.unwrap_or_default())
    }

    pub fn read(directory: &Path) -> Result<Option<Self>, String> {
        let path = directory.join(FILE);
        match fs::symlink_metadata(&path) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.to_string()),
        }
        let _state = State::open(directory, false)?;
        Self::read_file(&path)
    }

    fn read_file(path: &Path) -> Result<Option<Self>, String> {
        match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.is_file() => {}
            Ok(metadata)
                if metadata.is_symlink()
                    && fs::metadata(path).is_ok_and(|target| target.is_file()) => {}
            Ok(_) => return Err("Tanım dosyası normal bir dosya değil".into()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.to_string()),
        }
        Self::parse(&fs::read_to_string(path).map_err(|e| e.to_string())?).map(Some)
    }

    fn parse(text: &str) -> Result<Self, String> {
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return Err("Geçersiz tanım dosyası".into());
        }
        let mut items = Vec::new();
        for line in lines {
            let [name, left, middle, right, effect, level] =
                line.split('|').collect::<Vec<_>>()[..]
            else {
                return Err("Geçersiz tanım satırı".into());
            };
            items.push(Preset {
                name: name.into(),
                keyboard: Keyboard {
                    colors: [left.parse()?, middle.parse()?, right.parse()?],
                    effect: effect.parse()?,
                    level: level.parse()?,
                },
            });
            if items.len() > MAX {
                return Err("En fazla 12 tanım eklenebilir".into());
            }
        }
        let presets = Self(items);
        presets.validate()?;
        Ok(presets)
    }

    fn validate(&self) -> Result<(), String> {
        if self.0.len() > MAX {
            return Err("En fazla 12 tanım eklenebilir".into());
        }
        for (i, p) in self.0.iter().enumerate() {
            let name = p.name.trim();
            if name.is_empty()
                || p.name.chars().count() > 20
                || p.name.chars().any(|c| {
                    c.is_control() || is_format(c) || matches!(c, '|' | '\u{2028}' | '\u{2029}')
                })
            {
                return Err(
                    "Ad 1–20 karakter olmalı, |, kontrol veya biçim karakteri içeremez".into(),
                );
            }
            if name.chars().all(is_decimal_digit) || name.parse::<usize>().is_ok() {
                return Err("Tanım adı sayı olamaz".into());
            }
            if self.0[..i]
                .iter()
                .any(|other| same_name(&other.name, &p.name))
            {
                return Err("Bu tanım adı zaten kullanılıyor".into());
            }
            if p.keyboard.effect.is_off() {
                return Err("Kapalı efekt saklanamaz".into());
            }
        }
        Ok(())
    }

    pub fn find(&self, selector: &str) -> Option<&Preset> {
        selector
            .parse::<usize>()
            .ok()
            .and_then(|n| n.checked_sub(1))
            .and_then(|i| self.0.get(i))
            .or_else(|| self.0.iter().find(|p| same_name(&p.name, selector)))
    }

    pub fn next_name(&self) -> String {
        (1..)
            .map(|i| format!("Tanım {i}"))
            .find(|name| self.find(name).is_none())
            .unwrap()
    }

    pub fn save(&self, directory: &Path, damaged_on_load: bool) -> Result<Option<String>, String> {
        self.validate()?;
        let state = State::open(directory, true)?;
        let path = directory.join(FILE);
        let backup = match Self::read_file(&path) {
            Ok(Some(_)) if damaged_on_load => {
                return Err("Tanım dosyası değişti, uygulamayı yeniden açın".into());
            }
            Ok(Some(_)) => None,
            Ok(None) if !damaged_on_load => None,
            Ok(None) | Err(_) => Some(
                backup_damaged_file(&path)
                    .map(|name| format!("Bozuk tanım dosyası {name} olarak yedeklendi"))
                    .map_err(|error| format!("Bozuk tanım dosyası yedeklenemedi · {error}"))?,
            ),
        };
        let result = state.replace(FILE, |file| {
            writeln!(file, "{HEADER}")?;
            for p in &self.0 {
                let Keyboard {
                    colors: [l, m, r],
                    effect,
                    level,
                } = p.keyboard;
                writeln!(file, "{}|{l}|{m}|{r}|{effect}|{level}", p.name)?;
            }
            Ok(())
        });
        match (result, backup) {
            (Ok(()), backup) => Ok(backup),
            (Err(error), Some(backup)) => Err(format!("{backup} · {error}")),
            (Err(error), None) => Err(error),
        }
    }
}

fn backup_damaged_file(path: &Path) -> io::Result<String> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(io::Error::other("Tanım dosyası normal bir dosya değil"));
    }
    let mut suffix = 0_u64;
    loop {
        let name = if suffix == 0 {
            format!("{FILE}.bad")
        } else {
            format!("{FILE}.bad.{suffix}")
        };
        // The hard link preserves the original bytes across atomic replacement
        // and fails if the backup name is already occupied.
        match fs::hard_link(path, path.with_file_name(&name)) {
            Ok(()) => return Ok(name),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => suffix += 1,
            Err(error) => return Err(error),
        }
    }
}

// Unicode 17.0 General_Category (Nd and Cf).
// https://www.unicode.org/Public/17.0.0/ucd/extracted/DerivedGeneralCategory.txt
fn is_decimal_digit(c: char) -> bool {
    matches!(
        c as u32,
        0x0030..=0x0039
            | 0x0660..=0x0669
            | 0x06F0..=0x06F9
            | 0x07C0..=0x07C9
            | 0x0966..=0x096F
            | 0x09E6..=0x09EF
            | 0x0A66..=0x0A6F
            | 0x0AE6..=0x0AEF
            | 0x0B66..=0x0B6F
            | 0x0BE6..=0x0BEF
            | 0x0C66..=0x0C6F
            | 0x0CE6..=0x0CEF
            | 0x0D66..=0x0D6F
            | 0x0DE6..=0x0DEF
            | 0x0E50..=0x0E59
            | 0x0ED0..=0x0ED9
            | 0x0F20..=0x0F29
            | 0x1040..=0x1049
            | 0x1090..=0x1099
            | 0x17E0..=0x17E9
            | 0x1810..=0x1819
            | 0x1946..=0x194F
            | 0x19D0..=0x19D9
            | 0x1A80..=0x1A89
            | 0x1A90..=0x1A99
            | 0x1B50..=0x1B59
            | 0x1BB0..=0x1BB9
            | 0x1C40..=0x1C49
            | 0x1C50..=0x1C59
            | 0xA620..=0xA629
            | 0xA8D0..=0xA8D9
            | 0xA900..=0xA909
            | 0xA9D0..=0xA9D9
            | 0xA9F0..=0xA9F9
            | 0xAA50..=0xAA59
            | 0xABF0..=0xABF9
            | 0xFF10..=0xFF19
            | 0x104A0..=0x104A9
            | 0x10D30..=0x10D39
            | 0x10D40..=0x10D49
            | 0x11066..=0x1106F
            | 0x110F0..=0x110F9
            | 0x11136..=0x1113F
            | 0x111D0..=0x111D9
            | 0x112F0..=0x112F9
            | 0x11450..=0x11459
            | 0x114D0..=0x114D9
            | 0x11650..=0x11659
            | 0x116C0..=0x116C9
            | 0x116D0..=0x116E3
            | 0x11730..=0x11739
            | 0x118E0..=0x118E9
            | 0x11950..=0x11959
            | 0x11BF0..=0x11BF9
            | 0x11C50..=0x11C59
            | 0x11D50..=0x11D59
            | 0x11DA0..=0x11DA9
            | 0x11DE0..=0x11DE9
            | 0x11F50..=0x11F59
            | 0x16130..=0x16139
            | 0x16A60..=0x16A69
            | 0x16AC0..=0x16AC9
            | 0x16B50..=0x16B59
            | 0x16D70..=0x16D79
            | 0x1CCF0..=0x1CCF9
            | 0x1D7CE..=0x1D7FF
            | 0x1E140..=0x1E149
            | 0x1E2F0..=0x1E2F9
            | 0x1E4F0..=0x1E4F9
            | 0x1E5F1..=0x1E5FA
            | 0x1E950..=0x1E959
            | 0x1FBF0..=0x1FBF9
    )
}

fn is_format(c: char) -> bool {
    matches!(
        c as u32,
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}

fn same_name(a: &str, b: &str) -> bool {
    // Include Turkish dotted and dotless I in case-insensitive matches.
    let fold = |name: &str| name.to_uppercase().replace('İ', "I");
    fold(a) == fold(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::TempDir;

    #[test]
    fn seeds_round_trip_and_empty_list_stays_empty() {
        let dir = TempDir::new();
        let mut data = Presets::load(&dir.0).unwrap();
        assert!(!dir.0.join(FILE).exists());
        assert_eq!(data.0.len(), 3);
        for (i, (colors, effect)) in [
            (["FF0000", "00FF00", "0000FF"], 1),
            (["FFFFFF"; 3], 1),
            (["8000FF"; 3], 3),
        ]
        .into_iter()
        .enumerate()
        {
            let p = &data.0[i];
            assert_eq!(p.name, format!("Tanım {}", i + 1));
            assert_eq!(p.keyboard.colors.map(|c| c.to_string()), colors);
            assert_eq!(
                (p.keyboard.effect.number(), p.keyboard.level.number()),
                (effect, 2)
            );
        }
        data.0[0].name = "ş".repeat(20);
        data.0[1].keyboard.level = "0".parse().unwrap();
        data.save(&dir.0, false).unwrap();
        assert_eq!(Presets::load(&dir.0).unwrap(), data);
        data.0.clear();
        data.save(&dir.0, false).unwrap();
        assert_eq!(Presets::load(&dir.0).unwrap(), data);
    }

    #[test]
    fn validation_on_write_and_read() {
        let dir = TempDir::new();
        let mut data = Presets::default();
        for name in [
            "",
            " ",
            "123",
            "１２３",
            "+1",
            "123456789012345678901",
            "a|b",
            "ab\nc",
            "a\tb",
            "a\u{0085}b",
            "a\u{202e}b",
            "a\u{2066}b",
            "a\u{200b}b",
            "a\u{e0001}b",
            "TANIM 2",
        ] {
            data.0[0].name = name.into();
            assert!(data.save(&dir.0, false).is_err(), "{name:?}");
        }
        assert!(!dir.0.join(FILE).exists());
        for row in [
            "123|FF0000|FFFFFF|FFFFFF|1|2",
            "a\u{202e}b|FF0000|FFFFFF|FFFFFF|1|2",
            "x|FF0000|FFFFFF|FFFFFF|0|2",
            "x|FF0000|FFFFFF|FFFFFF|2|2",
            "x|FF0000|FFFFFF|FFFFFF|1|3",
            "x|FF0000|FFFFFF|FFFFFF|1",
            "x|FF0000|FFFFFF|FFFFFF|1|2\nX|FF0000|FFFFFF|FFFFFF|1|2",
        ] {
            assert!(Presets::parse(&format!("{HEADER}\n{row}")).is_err());
        }
        let mut data = Presets::default();
        while data.0.len() < MAX {
            data.0.push(Preset {
                name: data.next_name(),
                keyboard: Keyboard::default(),
            });
        }
        data.save(&dir.0, false).unwrap();
        data.0.push(Preset {
            name: data.next_name(),
            keyboard: Keyboard::default(),
        });
        assert!(data.save(&dir.0, false).is_err());
        assert_eq!(Presets::load(&dir.0).unwrap().0.len(), MAX);
    }
}
