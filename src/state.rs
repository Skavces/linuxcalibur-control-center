use crate::model::{Keyboard, LedSettings, Level, PowerMode, Zone};
use std::env;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn directory(fake_mode: bool, override_dir: Option<OsString>) -> Result<PathBuf, String> {
    if let Some(dir) = override_dir.filter(|dir| !dir.is_empty()) {
        return Ok(dir.into());
    }
    if fake_mode {
        return Err(
            "EXCALIBUR_FAKE=1 requires a non-empty EXCALIBUR_STATE_DIR for LED state".into(),
        );
    }

    let process_status = fs::read_to_string("/proc/self/status")
        .map_err(|error| format!("cannot determine effective UID: {error}"))?;
    let uid = process_status
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .and_then(|uids| uids.split_whitespace().nth(1))
        .ok_or("cannot determine effective UID from /proc/self/status")?;
    if uid == "0" {
        return Ok(PathBuf::from("/var/lib/linuxcalibur-control-center"));
    }

    if let Some(base) = env::var_os("XDG_STATE_HOME").filter(|dir| !dir.is_empty()) {
        return Ok(PathBuf::from(base).join("linuxcalibur-control-center"));
    }
    let home = env::var_os("HOME")
        .filter(|dir| !dir.is_empty())
        .ok_or("set HOME, XDG_STATE_HOME, or EXCALIBUR_STATE_DIR to locate LED state")?;
    Ok(PathBuf::from(home).join(".local/state/linuxcalibur-control-center"))
}

#[derive(Debug, PartialEq, Eq)]
pub enum Saved {
    Single(LedSettings),
    Keyboard(Keyboard),
}

impl Saved {
    fn parse(contents: &str) -> Result<Self, String> {
        let mut lines = contents.lines();
        if lines.next() == Some("keyboard-v1") {
            let [left, middle, right, level, effect] = lines.collect::<Vec<_>>()[..] else {
                return Err("invalid keyboard state".into());
            };
            let effect = effect.parse()?;
            return Ok(Self::Keyboard(Keyboard {
                colors: [left.parse()?, middle.parse()?, right.parse()?],
                level: level.parse::<Level>()?.for_effect(effect),
                effect,
            }));
        }
        let fields = contents.lines().map(|line| {
            line.split_once('=')
                .ok_or_else(|| format!("invalid state line {line:?}"))
        });
        LedSettings::from_fields(fields).map(Self::Single)
    }
}

pub struct State {
    path: PathBuf,
    _lock: File,
}

impl State {
    pub fn open(directory: &Path, create: bool) -> Result<Self, String> {
        let path = directory.join("state");
        let open = || {
            if create {
                fs::create_dir_all(directory)?;
            }
            // Lock the directory so replacing the state file keeps the lock valid.
            let lock = File::open(directory)?;
            lock.lock()?;
            Ok::<_, io::Error>(lock)
        };
        let lock =
            open().map_err(|error| format!("cannot open state at {}: {error}", path.display()))?;
        Ok(Self { path, _lock: lock })
    }

    pub fn load(&self) -> Result<Saved, String> {
        self.load_optional()?
            .ok_or_else(|| format!("cannot read {}: no saved state", self.path.display()))
    }

    pub fn load_optional(&self) -> Result<Option<Saved>, String> {
        match fs::read_to_string(&self.path) {
            Ok(contents) => Saved::parse(&contents)
                .map(Some)
                .map_err(|error| format!("{}: {error}", self.path.display())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("cannot read {}: {e}", self.path.display())),
        }
    }

    pub fn power(directory: &Path) -> Result<Option<PowerMode>, String> {
        let path = directory.join("power");
        match fs::read_to_string(&path) {
            Ok(text) => text
                .trim()
                .parse()
                .map(Some)
                .map_err(|e: String| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("cannot read {}: {e}", path.display())),
        }
    }

    pub fn save_power(&self, mode: PowerMode) -> Result<(), String> {
        self.replace("power", |file| writeln!(file, "{}", mode.name()))
    }

    pub fn keyboard(directory: &Path) -> Result<Keyboard, String> {
        if !directory
            .join("state")
            .try_exists()
            .map_err(|e| e.to_string())?
        {
            return Ok(Keyboard::default());
        }
        Ok(match Self::open(directory, false)?.load()? {
            Saved::Single(led) => led.into(),
            Saved::Keyboard(keyboard) => keyboard,
        })
    }

    pub fn save_led(&self, led: LedSettings) -> Result<(), String> {
        if !matches!(led.zone, Zone::Keyboard | Zone::All)
            && self.path.try_exists().map_err(|e| e.to_string())?
            && let Saved::Keyboard(mut keyboard) = self.load()?
        {
            // keyboard-v1 has one shared effect and level, and no bias/logo fields.
            let Some(i) = Keyboard::ZONES
                .iter()
                .position(|&(zone, _)| zone == led.zone)
            else {
                return Ok(());
            };
            keyboard.colors[i] = led.color;
            return self.save(Saved::Keyboard(keyboard));
        }
        self.save(Saved::Single(led))
    }

    pub fn save(&self, settings: Saved) -> Result<(), String> {
        self.replace("state", |file| {
            match settings {
                Saved::Keyboard(Keyboard {
                    colors: [left, middle, right],
                    level,
                    effect,
                }) => writeln!(
                    file,
                    "keyboard-v1\n{left}\n{middle}\n{right}\n{level}\n{effect}"
                )?,
                Saved::Single(settings) => write!(
                    file,
                    "zone={}\ncolor={}\nlevel={}\neffect={}\n",
                    settings.zone, settings.color, settings.level, settings.effect
                )?,
            }
            Ok(())
        })
    }

    pub(crate) fn replace(
        &self,
        name: &str,
        write_contents: impl FnOnce(&mut File) -> io::Result<()>,
    ) -> Result<(), String> {
        let path = self.path.with_file_name(name);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temp = self
            .path
            .with_file_name(format!(".{name}.{}.{nonce}.tmp", process::id()));
        let save = || {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)?;
            let result = (|| {
                write_contents(&mut file)?;
                file.sync_all()?;
                fs::rename(&temp, &path)
            })();
            if result.is_err() {
                let _ = fs::remove_file(&temp);
            }
            result
        };
        save().map_err(|error| format!("cannot save {}: {error}", path.display()))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub struct TempDir(pub PathBuf);

    impl TempDir {
        pub fn new() -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);
            let base = env::temp_dir();
            loop {
                let serial = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
                let path = base.join(format!(
                    "linuxcalibur-control-center-test-{}-{serial}",
                    process::id()
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("cannot create temporary directory: {error}"),
                }
            }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn round_trips_led_state() {
        let temp = TempDir::new();
        let settings = LedSettings {
            zone: "kbd".parse().unwrap(),
            color: "05ab00".parse().unwrap(),
            level: "1".parse().unwrap(),
            effect: "7".parse().unwrap(),
        };
        let directory = temp.0.join("nested");
        State::open(&directory, true)
            .unwrap()
            .save(Saved::Single(settings))
            .unwrap();
        assert_eq!(
            State::open(&directory, false).unwrap().load().unwrap(),
            Saved::Single(settings)
        );
        assert_eq!(
            fs::read_to_string(directory.join("state")).unwrap(),
            "zone=kbd\ncolor=05AB00\nlevel=1\neffect=7\n"
        );
    }
}
