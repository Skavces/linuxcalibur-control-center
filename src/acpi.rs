use crate::model::{LedSettings, Status};
use crate::protocol::{self, Frame};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

const CALL_PATH: &str = "/proc/acpi/call";
const BOARD_PATH: &str = "/sys/class/dmi/id/board_name";
const SUPPORTED_BOARD: &str = "NLAK 001";

pub trait Transport {
    fn status(&mut self) -> Result<Status, String>;
    fn set_led(&mut self, settings: LedSettings) -> Result<(), String>;
}

pub struct AcpiCall<'a> {
    call_path: &'a Path,
    board_path: &'a Path,
}

impl Default for AcpiCall<'_> {
    fn default() -> Self {
        Self {
            call_path: Path::new(CALL_PATH),
            board_path: Path::new(BOARD_PATH),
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
        self.submit(&protocol::status_request())?;
        let response = self.call("WQAA", r"\_SB.GWMI.WQAA 0x0")?;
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
}

#[derive(Default)]
pub struct Fake {
    writes: Vec<Frame>,
}

impl Transport for Fake {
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

    #[test]
    fn status_checks_board_before_opening_transport_each_time() {
        let temp = TempDir::new();
        let board_path = temp.0.join("board_name");
        let call_path = temp.0.join("missing_call");
        let mut acpi = AcpiCall {
            call_path: &call_path,
            board_path: &board_path,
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
