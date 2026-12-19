mod acpi;
mod model;
mod protocol;
mod state;

use acpi::{AcpiCall, Fake, Transport};
use model::{Effect, LedSettings};
use state::State;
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
        [] | ["help" | "--help" | "-h"] => {
            writeln!(
                output,
                "\
Usage:
  excalibur-tui status
  excalibur-tui led --zone all|kbd|bias|logo|<3-8> --color RRGGBB --level 0-2 --effect N
  excalibur-tui apply
  excalibur-tui help

kbd selects all three keyboard zones. N is 0-{}.
EXCALIBUR_FAKE=1 uses the in-memory backend.
EXCALIBUR_STATE_DIR overrides the LED state directory and is required for led and apply in fake mode.",
                Effect::MAX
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
        ["led", options @ ..] => {
            let settings = parse_led(options)?;
            let directory = state_dir()?;
            transport.set_led(settings)?;
            State::open(&directory, true)
                .and_then(|state| state.save(settings))
                .map_err(|error| format!("LED settings applied but {error}"))?;
        }
        ["apply"] => {
            let state = State::open(&state_dir()?, false)?;
            transport.set_led(state.load()?)?;
        }
        [command, ..] => {
            return Err(format!(
                "invalid command or arguments for {command:?}, see 'excalibur-tui help'"
            ));
        }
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
            let _ = writeln!(io::stderr().lock(), "excalibur-tui: {error}");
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
        "led", "--zone", "kbd", "--color", "ff0000", "--level", "2", "--effect", "8",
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

        let error = run(
            &[
                "led", "--zone", "6", "--color", "ff0000", "--level", "2", "--effect", "9",
            ],
            &mut fake,
            &mut output,
            directory,
        )
        .unwrap_err();
        assert_eq!(error, "invalid effect \"9\", expected 0-8");
        assert!(run(&["apply"], &mut fake, &mut output, directory).is_err());
        assert!(fake.writes().is_empty());
        assert!(!temp.0.join("state").exists());
    }

    #[test]
    fn fake_cli_requires_state_directory_for_led_and_apply() {
        let mut fake = Fake::default();
        let mut output = Vec::new();
        for args in [LED_ARGS, &["apply"]] {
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

    #[test]
    fn failed_led_write_does_not_create_state_directory() {
        struct FailingTransport;

        impl Transport for FailingTransport {
            fn status(&mut self) -> Result<Status, String> {
                unreachable!()
            }

            fn set_led(&mut self, _: LedSettings) -> Result<(), String> {
                Err("simulated LED write failure".into())
            }
        }

        let temp = TempDir::new();
        let directory = temp.0.join("nested");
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
}
