use crate::model::LedSettings;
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
        return Ok(PathBuf::from("/var/lib/excalibur-tui"));
    }

    if let Some(base) = env::var_os("XDG_STATE_HOME").filter(|dir| !dir.is_empty()) {
        return Ok(PathBuf::from(base).join("excalibur-tui"));
    }
    let home = env::var_os("HOME")
        .filter(|dir| !dir.is_empty())
        .ok_or("set HOME, XDG_STATE_HOME, or EXCALIBUR_STATE_DIR to locate LED state")?;
    Ok(PathBuf::from(home).join(".local/state/excalibur-tui"))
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

    pub fn load(&self) -> Result<LedSettings, String> {
        let contents = fs::read_to_string(&self.path)
            .map_err(|error| format!("cannot read {}: {error}", self.path.display()))?;
        let fields = contents.lines().map(|line| {
            line.split_once('=')
                .ok_or_else(|| format!("invalid state line {line:?}"))
        });
        LedSettings::from_fields(fields)
            .map_err(|error| format!("{}: {error}", self.path.display()))
    }

    pub fn save(&self, settings: LedSettings) -> Result<(), String> {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temp = self
            .path
            .with_file_name(format!(".state.{}.{nonce}.tmp", process::id()));
        let save = || {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)?;
            let result = (|| {
                write!(
                    file,
                    "zone={}\ncolor={}\nlevel={}\neffect={}\n",
                    settings.zone, settings.color, settings.level, settings.effect
                )?;
                file.sync_all()?;
                fs::rename(&temp, &self.path)
            })();
            if result.is_err() {
                let _ = fs::remove_file(&temp);
            }
            result
        };
        save().map_err(|error| format!("cannot save {}: {error}", self.path.display()))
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
                let path = base.join(format!("excalibur-tui-test-{}-{serial}", process::id()));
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
            effect: "8".parse().unwrap(),
        };
        let directory = temp.0.join("nested");
        State::open(&directory, true)
            .unwrap()
            .save(settings)
            .unwrap();
        assert_eq!(
            State::open(&directory, false).unwrap().load().unwrap(),
            settings
        );
        assert_eq!(
            fs::read_to_string(directory.join("state")).unwrap(),
            "zone=kbd\ncolor=05AB00\nlevel=1\neffect=8\n"
        );
    }
}
