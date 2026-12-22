mod acpi;
mod model;
mod presets;
mod protocol;
mod state;
mod sysinfo;
mod tui;

use acpi::{AcpiCall, Fake, Transport};
use model::{Effect, LedSettings};
use state::{Saved, State};
use std::env;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

fn run(
    args: &[&str],
    transport: &mut dyn Transport,
    output: &mut impl Write,
    state_dir: impl FnOnce() -> Result<PathBuf, String>,
) -> Result<(), String> {
    match args {
        [] => tui::run(transport, &state_dir()?)?,
        ["help" | "--help" | "-h"] => {
            writeln!(
                output,
                "\
Usage:
  linuxcalibur-control-center
  linuxcalibur-control-center status
  linuxcalibur-control-center led --zone all|kbd|bias|logo|<3-8> --color RRGGBB --level 0-2 --effect N
  linuxcalibur-control-center mode ofis|oyun|performans
  linuxcalibur-control-center apply
  linuxcalibur-control-center preset list
  linuxcalibur-control-center preset apply <number|name>
  linuxcalibur-control-center help

kbd selects all three keyboard zones. N is one of {}.
EXCALIBUR_FAKE=1 uses the in-memory backend.
EXCALIBUR_STATE_DIR overrides the state directory and is required for the TUI, led, mode, apply and preset in fake mode.",
                Effect::codes()
            )
            .map_err(|error| format!("cannot print help: {error}"))?;
        }
        ["status"] => {
            let status = transport.status()?;
            writeln!(
                output,
                "CPU: {} °C, {} RPM\nGPU: {} °C, {} RPM",
                status.cpu_c, status.cpu_rpm, status.gpu_c, status.gpu_rpm
            )
            .map_err(|error| format!("cannot print status: {error}"))?;
        }
        ["mode", name] => {
            let mode = name.parse()?;
            let directory = state_dir()?;
            transport.set_power(mode)?;
            State::open(&directory, true)
                .and_then(|state| state.save_power(mode))
                .map_err(|e| format!("Power mode applied but {e}"))?;
        }
        ["led", options @ ..] => {
            let settings = parse_led(options)?;
            let directory = state_dir()?;
            transport.set_led(settings)?;
            State::open(&directory, true)
                .and_then(|state| state.save_led(settings))
                .map_err(|error| format!("LED settings applied but {error}"))?;
        }
        ["preset", "list"] => {
            let presets = presets::Presets::load(&state_dir()?)?;
            for (i, p) in presets.0.iter().enumerate() {
                let [l, m, r] = p.keyboard.colors;
                let (_, effect) = Effect::active()
                    .iter()
                    .find(|(code, _)| *code == p.keyboard.effect)
                    .expect("validated preset");
                writeln!(
                    output,
                    "{}. {}  {effect}  {l} {m} {r}  {}/2",
                    i + 1,
                    p.name,
                    p.keyboard.level
                )
                .map_err(|e| e.to_string())?;
            }
        }
        ["preset", "apply", selector] => {
            let directory = state_dir()?;
            let presets = presets::Presets::load(&directory)?;
            let preset = presets
                .find(selector)
                .ok_or_else(|| format!("Tanım bulunamadı: {selector}"))?;
            write_keyboard(transport, preset.keyboard)?;
            State::open(&directory, true)
                .and_then(|state| state.save(Saved::Keyboard(preset.keyboard)))
                .map_err(|error| format!("LED settings applied but {error}"))?;
        }
        ["apply"] => {
            let directory = state_dir()?;
            let state = State::open(&directory, false)?;
            let power = State::power(&directory);
            let led = state.load_optional();
            if matches!((&led, &power), (Ok(None), Ok(None))) {
                return Err("no saved LED or power state".into());
            }
            let led = led.and_then(|saved| match saved {
                Some(Saved::Single(settings)) => transport.set_led(settings),
                Some(Saved::Keyboard(keyboard)) => write_keyboard(transport, keyboard),
                None => Ok(()),
            });
            let power = power.and_then(|mode| match mode {
                Some(mode) => transport.set_power(mode),
                None => Ok(()),
            });
            match (led, power) {
                (Err(a), Err(b)) => return Err(format!("LED: {a}\nSistem modu: {b}")),
                (Err(e), _) | (_, Err(e)) => return Err(e),
                _ => {}
            }
        }
        [command, ..] => {
            return Err(format!(
                "invalid command or arguments for {command:?}, see 'linuxcalibur-control-center help'"
            ));
        }
    }
    Ok(())
}

fn write_keyboard(transport: &mut dyn Transport, keyboard: model::Keyboard) -> Result<(), String> {
    write_zones(transport, keyboard.settings())
}

fn write_zones(
    transport: &mut dyn Transport,
    zones: impl Iterator<Item = (&'static str, LedSettings)>,
) -> Result<(), String> {
    let mut written = Vec::new();
    for (name, settings) in zones {
        if let Err(error) = transport.set_led(settings) {
            let progress = if written.is_empty() {
                "Yazıldığı doğrulanan bölge yok".into()
            } else {
                format!("{} yazıldı", written.join(" ve "))
            };
            return Err(format!(
                "{progress}, {name} ({}) hata verdi: {error}. Işık karışık kalmış olabilir, ayarlar kaydedilmedi.",
                settings.zone
            ));
        }
        written.push(name);
    }
    Ok(())
}

fn parse_led(options: &[&str]) -> Result<LedSettings, String> {
    let pairs = options.chunks_exact(2);
    if let [option] = pairs.remainder() {
        return Err(format!("missing value for {option:?}"));
    }
    let fields = pairs.map(|pair| {
        let name = pair[0]
            .strip_prefix("--")
            .ok_or_else(|| format!("expected an LED option, got {:?}", pair[0]))?;
        Ok((name, pair[1]))
    });
    LedSettings::from_fields(fields)
}

fn cli() -> Result<(), String> {
    let args = env::args_os()
        .skip(1)
        .map(|arg| {
            arg.into_string()
                .map_err(|_| "arguments must be valid UTF-8".to_owned())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let fake_mode = env::var_os("EXCALIBUR_FAKE").is_some_and(|value| value == "1");
    let mut fake = Fake::default();
    let mut acpi = AcpiCall::default();
    let transport: &mut dyn Transport = if fake_mode { &mut fake } else { &mut acpi };
    run(&args, transport, &mut io::stdout().lock(), || {
        state::directory(fake_mode, env::var_os("EXCALIBUR_STATE_DIR"))
    })
}

fn main() -> ExitCode {
    match cli() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr().lock(), "linuxcalibur-control-center: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Status;
    use crate::state::tests::TempDir;

    const LED_ARGS: &[&str] = &[
        "led", "--zone", "kbd", "--color", "ff0000", "--level", "2", "--effect", "7",
    ];

    #[test]
    fn fake_cli_reads_status_sets_and_reapplies_led() {
        let temp = TempDir::new();
        let mut fake = Fake::default();
        let mut output = Vec::new();
        let directory = || Ok(temp.0.join("nested"));

        run(&["status"], &mut fake, &mut output, directory).unwrap();
        assert_eq!(
            String::from_utf8(output.clone()).unwrap(),
            "CPU: 43 °C, 2425 RPM\nGPU: 0 °C, 2588 RPM\n"
        );
        assert!(fake.writes().is_empty());

        run(LED_ARGS, &mut fake, &mut output, directory).unwrap();
        let written = fake.writes().to_vec();
        assert_eq!(
            written.iter().map(|frame| frame[4]).collect::<Vec<_>>(),
            [3, 4, 5]
        );

        let mut replay = Fake::default();
        run(&["apply"], &mut replay, &mut output, directory).unwrap();
        assert_eq!(replay.writes(), written);
    }

    #[test]
    fn fake_cli_rejects_invalid_effect_and_missing_state() {
        let temp = TempDir::new();
        let mut fake = Fake::default();
        let mut output = Vec::new();
        let directory = || Ok(temp.0.clone());

        for effect in ["2", "4", "5", "8", "9", "-1", "256", "abc", "+1", "01"] {
            let error = run(
                &[
                    "led", "--zone", "6", "--color", "ff0000", "--level", "2", "--effect", effect,
                ],
                &mut fake,
                &mut output,
                directory,
            )
            .unwrap_err();
            assert_eq!(
                error,
                format!("invalid effect {effect:?}, expected 0, 1, 3, 6, 7")
            );
        }
        assert!(run(&["apply"], &mut fake, &mut output, directory).is_err());
        assert!(fake.writes().is_empty());
        assert!(!temp.0.join("state").exists());
    }

    #[test]
    fn single_zone_preserves_keyboard_state() {
        let dir = TempDir::new();
        let mut expected = model::Keyboard::default();
        State::open(&dir.0, true)
            .unwrap()
            .save(Saved::Keyboard(expected))
            .unwrap();
        for (zone, index) in [
            ("4", Some(1)),
            ("bias", None),
            ("3", Some(2)),
            ("logo", None),
            ("5", Some(0)),
        ] {
            let mut args = LED_ARGS.to_vec();
            args[2] = zone;
            args[4] = "123456";
            args[6] = "1";
            let mut fake = Fake::default();
            run(&args, &mut fake, &mut Vec::new(), || Ok(dir.0.clone())).unwrap();
            assert_eq!(fake.writes().len(), 1);
            if let Some(i) = index {
                expected.colors[i] = args[4].parse().unwrap();
            }
            assert_eq!(
                State::open(&dir.0, false).unwrap().load().unwrap(),
                Saved::Keyboard(expected)
            );
        }
    }

    #[test]
    fn help_lists_valid_effect_codes() {
        let mut output = Vec::new();
        run(
            &["help"],
            &mut Fake::default(),
            &mut output,
            || unreachable!(),
        )
        .unwrap();
        assert!(
            String::from_utf8(output)
                .unwrap()
                .contains("N is one of 0, 1, 3, 6, 7.")
        );
    }

    #[test]
    fn fake_cli_turns_off_led_with_zero_level() {
        let temp = TempDir::new();
        let mut fake = Fake::default();
        let mut args = LED_ARGS.to_vec();
        *args.last_mut().unwrap() = "0";
        run(&args, &mut fake, &mut Vec::new(), || Ok(temp.0.clone())).unwrap();
        assert_eq!(fake.writes().len(), 3);
        for frame in fake.writes() {
            assert_eq!(frame[8..12], [0, 0, 255, 0]);
        }
        assert!(
            std::fs::read_to_string(temp.0.join("state"))
                .unwrap()
                .ends_with("level=0\neffect=0\n")
        );
    }

    #[test]
    fn fake_cli_requires_state_directory_for_led_and_apply() {
        let mut fake = Fake::default();
        let mut output = Vec::new();
        for args in [
            LED_ARGS,
            &["mode", "ofis"],
            &["apply"],
            &["preset", "list"],
            &["preset", "apply", "1"],
        ] {
            for override_dir in [None, Some("".into())] {
                let error = run(args, &mut fake, &mut output, || {
                    state::directory(true, override_dir)
                })
                .unwrap_err();
                assert_eq!(
                    error,
                    "EXCALIBUR_FAKE=1 requires a non-empty EXCALIBUR_STATE_DIR for LED state"
                );
            }
        }
        assert!(fake.writes().is_empty());
    }

    struct FailingTransport;

    impl Transport for FailingTransport {
        fn set_power(&mut self, _: model::PowerMode) -> Result<(), String> {
            Err("power failure".into())
        }
        fn status(&mut self) -> Result<Status, String> {
            unreachable!()
        }

        fn set_led(&mut self, _: LedSettings) -> Result<(), String> {
            Err("simulated LED write failure".into())
        }
    }

    #[test]
    fn mode_and_apply_keep_led_and_power_independent() {
        let temp = TempDir::new();
        let dir = || Ok(temp.0.clone());
        let mut out = Vec::new();
        let mut fake = Fake::default();
        assert!(run(&["mode", "3"], &mut fake, &mut out, dir).is_err());
        assert!(fake.writes().is_empty());
        for name in ["OFİS", "Oyun", "PERFORMANS"] {
            run(&["mode", name], &mut fake, &mut out, dir).unwrap();
            assert_eq!(State::power(&temp.0), Ok(Some(name.parse().unwrap())));
            let mut replay = Fake::default();
            run(&["apply"], &mut replay, &mut out, dir).unwrap();
            assert_eq!(replay.writes(), &fake.writes()[fake.writes().len() - 1..]);
        }
        assert!(!temp.0.join("state").exists());
        run(LED_ARGS, &mut fake, &mut out, dir).unwrap();
        let mut replay = Fake::default();
        run(&["apply"], &mut replay, &mut out, dir).unwrap();
        assert_eq!(&replay.writes()[..3], &fake.writes()[3..]);
        assert_eq!(replay.writes()[3], fake.writes()[2]);
        let err = run(&["apply"], &mut FailingTransport, &mut out, dir).unwrap_err();
        assert!(err.contains("LED write failure") && err.contains("power failure"));
        std::fs::write(temp.0.join("power"), "broken").unwrap();
        assert!(State::power(&temp.0).is_err());
        let mut replay = Fake::default();
        assert!(run(&["apply"], &mut replay, &mut out, dir).is_err());
        assert_eq!(replay.writes(), &fake.writes()[3..]);
        std::fs::write(temp.0.join("power"), "oyun").unwrap();
        std::fs::write(temp.0.join("state"), "broken").unwrap();
        let mut replay = Fake::default();
        assert!(run(&["apply"], &mut replay, &mut out, dir).is_err());
        assert_eq!(replay.writes(), &[fake.writes()[1]]);
    }

    #[test]
    fn failed_led_or_power_write_does_not_create_state_directory() {
        let temp = TempDir::new();
        let directory = temp.0.join("nested");
        assert!(
            run(
                &["mode", "ofis"],
                &mut FailingTransport,
                &mut Vec::new(),
                || Ok(directory.clone())
            )
            .is_err()
        );
        assert!(!directory.exists());
        let error = run(LED_ARGS, &mut FailingTransport, &mut Vec::new(), || {
            Ok(directory.clone())
        })
        .unwrap_err();
        assert_eq!(error, "simulated LED write failure");
        assert!(!directory.exists());
    }

    #[test]
    fn manifest_declares_file_lock_minimum_rust_version() {
        assert_eq!(env!("CARGO_PKG_RUST_VERSION"), "1.89");
    }

    #[test]
    fn cli_presets_list_apply_and_replay() {
        let temp = TempDir::new();
        let dir = || Ok(temp.0.join("nested"));
        let mut out = Vec::new();
        let mut fake = Fake::default();
        run(&["preset", "list"], &mut fake, &mut out, dir).unwrap();
        let list = String::from_utf8(out).unwrap();
        assert!(list.contains("1. Tanım 1  Statik  FF0000 00FF00 0000FF"));
        assert!(list.contains("3. Tanım 3  Nefes  8000FF 8000FF 8000FF"));
        assert!(!dir().unwrap().exists());
        assert!(fake.writes().is_empty());
        for (selector, packed) in [
            ("1", [0x12ff0000u32, 0x1200ff00, 0x120000ff]),
            ("TANIM 3", [0x328000ff; 3]),
        ] {
            let mut fake = Fake::default();
            run(
                &["preset", "apply", selector],
                &mut fake,
                &mut Vec::new(),
                dir,
            )
            .unwrap();
            let expected = [5, 4, 3]
                .into_iter()
                .zip(packed)
                .map(|(zone, color)| {
                    let mut frame = [0; 32];
                    frame[..5].copy_from_slice(&[0, 0xfb, 0, 1, zone]);
                    frame[8..12].copy_from_slice(&color.to_le_bytes());
                    frame
                })
                .collect::<Vec<_>>();
            assert_eq!(fake.writes(), expected);
            let mut replay = Fake::default();
            run(&["apply"], &mut replay, &mut Vec::new(), dir).unwrap();
            assert_eq!(replay.writes(), expected);
            assert!(!dir().unwrap().join("presets").exists());
        }
    }

    #[test]
    fn cli_invalid_presets_never_write() {
        let temp = TempDir::new();
        let mut fake = Fake::default();
        for selector in ["0", "4", "yok", "1"] {
            if selector == "1" {
                std::fs::write(temp.0.join("presets"), "presets-v1\nbroken").unwrap();
            }
            assert!(
                run(
                    &["preset", "apply", selector],
                    &mut fake,
                    &mut Vec::new(),
                    || Ok(temp.0.clone())
                )
                .is_err()
            );
            assert!(fake.writes().is_empty());
            assert!(!temp.0.join("state").exists());
        }
    }
}
