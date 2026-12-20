use crate::model::{LedSettings, PowerMode, Status};
use crate::protocol::{self, Frame};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

const CALL_PATH: &str = "/proc/acpi/call";
const BOARD_PATH: &str = "/sys/class/dmi/id/board_name";
const SUPPORTED_BOARD: &str = "NLAK 001";

pub trait Transport {
    fn set_power(&mut self, mode: PowerMode) -> Result<(), String>;
    fn status(&mut self) -> Result<Status, String>;
    fn set_led(&mut self, settings: LedSettings) -> Result<(), String>;
}

pub struct AcpiCall<'a> {
    call_path: &'a Path,
    board_path: &'a Path,
    #[cfg(test)]
    mock: Option<(&'a str, &'a std::cell::RefCell<Vec<String>>)>,
}

impl Default for AcpiCall<'_> {
    fn default() -> Self {
        Self {
            call_path: Path::new(CALL_PATH),
            board_path: Path::new(BOARD_PATH),
            #[cfg(test)]
            mock: None,
        }
    }
}

impl AcpiCall<'_> {
    fn lock(&self) -> Result<File, String> {
        self.check_board()?;
        let path = self.call_path.display();
        let file =
            File::open(self.call_path).map_err(|error| format!("cannot open {path}: {error}"))?;
        file.lock()
            .map_err(|error| format!("cannot lock {path}: {error}"))?;
        Ok(file)
    }

    fn call(&self, method: &str, command: &str) -> Result<String, String> {
        let path = self.call_path.display();
        let result = || {
            self.check_board()?;
            #[cfg(test)]
            if let Some((bios, commands)) = self.mock {
                commands.borrow_mut().push(command.to_owned());
                return Ok(if method == "WQAA" { bios } else { "0xf" }.to_owned());
            }
            let mut file = OpenOptions::new()
                .write(true)
                .open(self.call_path)
                .map_err(|error| format!("cannot open {path} for writing: {error}"))?;
            // Each procfs write submits a command, so a short write must not be resumed.
            let written = file
                .write(command.as_bytes())
                .map_err(|error| format!("cannot write to {path}: {error}"))?;
            if written != command.len() {
                return Err(format!(
                    "short write to {path} ({written}/{} bytes)",
                    command.len()
                ));
            }
            // The driver expects a read buffer large enough for the entire reply.
            let mut buffer = [0; 4096];
            let count = File::open(self.call_path)
                .and_then(|mut file| file.read(&mut buffer))
                .map_err(|error| format!("cannot read {path}: {error}"))?;
            let response = std::str::from_utf8(&buffer[..count])
                .map_err(|error| format!("invalid response from {path}: {error}"))?;
            protocol::check_response(response)?;
            Ok(response.to_owned())
        };
        result().map_err(|error| format!("{method}: {error}"))
    }

    fn submit(&self, frame: &Frame) -> Result<(), String> {
        let command = format!(r"\_SB.GWMI.WSAA 0x0 b{}", protocol::hex(frame));
        self.call("WSAA", &command).map(|_| ())
    }

    fn query(&self, request: Frame) -> Result<String, String> {
        self.submit(&request)?;
        self.call("WQAA", r"\_SB.GWMI.WQAA 0x0")
    }

    fn check_board(&self) -> Result<(), String> {
        let board = fs::read_to_string(self.board_path).map_err(|error| {
            format!(
                "ACPI access refused, cannot read {}: {error}",
                self.board_path.display()
            )
        })?;
        let board = board.trim_end_matches(['\r', '\n']);
        if board != SUPPORTED_BOARD {
            return Err(format!(
                "ACPI access refused for board {board:?}, expected {SUPPORTED_BOARD:?}"
            ));
        }
        Ok(())
    }
}

impl Transport for AcpiCall<'_> {
    fn status(&mut self) -> Result<Status, String> {
        // The kernel module shares its reply buffer across callers.
        let _lock = self.lock()?;
        let response = self.query(protocol::status_request())?;
        protocol::decode_status(&response).map_err(|error| format!("WQAA: {error}"))
    }

    fn set_led(&mut self, settings: LedSettings) -> Result<(), String> {
        let _lock = self.lock()?;
        for (zone, frame) in protocol::led_requests(settings) {
            self.submit(&frame)
                .map_err(|error| format!("LED zone {zone}: {error}"))?;
        }
        Ok(())
    }

    fn set_power(&mut self, mode: PowerMode) -> Result<(), String> {
        let _lock = self.lock()?;
        let response = self.query(protocol::bios_request())?;
        let (version, _) = protocol::decode_bios(&response).map_err(|e| format!("WQAA: {e}"))?;
        if version < 0x104 {
            return Err(format!(
                "Sistem modu için BIOS 0x104 veya üzeri gerekli (mevcut: {version:#x})"
            ));
        }
        self.submit(&protocol::power_request(mode))
    }
}

#[derive(Default)]
pub struct Fake {
    writes: Vec<Frame>,
}

impl Transport for Fake {
    fn set_power(&mut self, mode: PowerMode) -> Result<(), String> {
        self.writes.push(protocol::power_request(mode));
        Ok(())
    }

    fn status(&mut self) -> Result<Status, String> {
        Ok(Status {
            cpu_c: 43,
            gpu_c: 0,
            cpu_rpm: 2425,
            gpu_rpm: 2588,
        })
    }

    fn set_led(&mut self, settings: LedSettings) -> Result<(), String> {
        self.writes
            .extend(protocol::led_requests(settings).map(|(_, frame)| frame));
        Ok(())
    }
}

#[cfg(test)]
impl Fake {
    pub fn writes(&self) -> &[Frame] {
        &self.writes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::TempDir;

    const BIOS: &str = "{0x0d, 0x01, 0x01, 0x02, 0x0f, 0x00, 0x00, 0x00, \
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, \
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, \
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00}";

    #[test]
    fn power_requires_supported_board_and_valid_bios_before_write() {
        assert_eq!(protocol::decode_bios(BIOS), Ok((0x10d, 15)));
        let d = TempDir::new();
        let board = d.0.join("board");
        let call = d.0.join("call");
        fs::write(&call, "").unwrap();
        let commands = std::cell::RefCell::new(Vec::new());
        let mut acpi = AcpiCall {
            call_path: &call,
            board_path: &board,
            mock: Some((BIOS, &commands)),
        };
        fs::write(&board, "other").unwrap();
        assert!(acpi.set_power(PowerMode::Office).is_err());
        assert!(commands.borrow().is_empty());
        fs::write(&board, SUPPORTED_BOARD).unwrap();
        for (response, allowed) in [
            (BIOS.replacen("0x0d", "0x03", 1), false),
            (BIOS.replacen("0x0d", "0x04", 1), true),
            (BIOS.to_owned(), true),
            (BIOS.replacen("0x02", "0x03", 1), false),
            (
                BIOS.replace(
                    "0x0d, 0x01, 0x01, 0x02, 0x0f",
                    "0x00, 0xfa, 0x01, 0x02, 0x00",
                ),
                false,
            ),
            ("{0x0d}".into(), false),
        ] {
            let mut acpi = AcpiCall {
                call_path: &call,
                board_path: &board,
                mock: Some((&response, &commands)),
            };
            let result = acpi.set_power(PowerMode::Office);
            assert_eq!(result.is_ok(), allowed, "{result:?}");
            let mut expected = vec![
                format!(r"\_SB.GWMI.WSAA 0x0 b00fa0102{}", "0".repeat(56)),
                r"\_SB.GWMI.WQAA 0x0".into(),
            ];
            if allowed {
                expected.push(format!(r"\_SB.GWMI.WSAA 0x0 b00fb000302{}", "0".repeat(54)));
            }
            assert_eq!(commands.take(), expected);
        }
    }

    #[test]
    fn all_transport_frames_avoid_power_reads() {
        let mut fake = Fake::default();
        let d = TempDir::new();
        let board = d.0.join("board");
        fs::write(&board, SUPPORTED_BOARD).unwrap();
        let commands = std::cell::RefCell::new(Vec::new());
        let mut acpi = AcpiCall {
            call_path: &d.0,
            board_path: &board,
            mock: Some((BIOS, &commands)),
        };
        for (mode, code) in [
            (PowerMode::Performance, 0),
            (PowerMode::Game, 1),
            (PowerMode::Office, 2),
        ] {
            fake.set_power(mode).unwrap();
            let mut expected = [0; 32];
            expected[..5].copy_from_slice(&[0, 0xfb, 0, 3, code]);
            assert_eq!(fake.writes().last(), Some(&expected));
            acpi.set_power(mode).unwrap();
        }
        for (_, led) in crate::model::Keyboard::default().settings() {
            acpi.set_led(led).unwrap();
            fake.set_led(led).unwrap();
        }
        // The mock returns a BIOS reply even for the status query.
        assert!(acpi.status().is_err());
        assert!(
            commands
                .borrow()
                .iter()
                .all(|cmd| !cmd.contains("b00fa0003"))
        );
        assert!(
            fake.writes()
                .iter()
                .all(|frame| frame[..4] != [0, 0xfa, 0, 3])
        );
    }

    #[test]
    fn status_checks_board_before_opening_transport_each_time() {
        let temp = TempDir::new();
        let board_path = temp.0.join("board_name");
        let call_path = temp.0.join("missing_call");
        let mut acpi = AcpiCall {
            call_path: &call_path,
            board_path: &board_path,
            mock: None,
        };

        assert!(acpi.status().unwrap_err().contains("cannot read"));
        fs::write(&board_path, "NLAK 001\n").unwrap();
        assert!(acpi.status().unwrap_err().contains("cannot open"));
        fs::write(&board_path, "NLAK 001 other\n").unwrap();
        let error = acpi.status().unwrap_err();
        assert_eq!(
            error,
            "ACPI access refused for board \"NLAK 001 other\", expected \"NLAK 001\""
        );
    }
}
