use crate::model::{LedSettings, PowerMode, Status};
use std::fmt::Write as _;

pub type Frame = [u8; 32];

const STATUS_HEADER: [u8; 4] = [0x00, 0xfa, 0x00, 0x02];
const LED_HEADER: [u8; 4] = [0x00, 0xfb, 0x00, 0x01];

fn encode(header: [u8; 4], args: [u32; 5]) -> Frame {
    let mut frame = [0; 32];
    frame[..4].copy_from_slice(&header);
    for (slot, arg) in frame[4..24].chunks_exact_mut(4).zip(args) {
        slot.copy_from_slice(&arg.to_le_bytes());
    }
    frame
}

pub fn status_request() -> Frame {
    encode(STATUS_HEADER, [0; 5])
}

pub fn bios_request() -> Frame {
    encode([0, 0xfa, 1, 2], [0; 5])
}

// Reading this function can reset the mode on some firmware.
pub fn power_request(mode: PowerMode) -> Frame {
    encode([0, 0xfb, 0, 3], [mode as u32, 0, 0, 0, 0])
}

pub fn led_requests(settings: LedSettings) -> impl Iterator<Item = (u32, Frame)> {
    settings.zone.codes().iter().map(move |&zone| {
        (
            zone,
            encode(LED_HEADER, [zone, settings.packed_color(), 0, 0, 0]),
        )
    })
}

pub fn hex(frame: &Frame) -> String {
    let mut hex = String::with_capacity(64);
    for byte in frame {
        // Formatting into a String is infallible.
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

fn response_text(response: &str) -> &str {
    response.trim_matches(|ch: char| ch == '\0' || ch.is_ascii_whitespace())
}

pub fn check_response(response: &str) -> Result<(), String> {
    let text = response_text(response);
    if text.starts_with("Error:") {
        Err(text.to_owned())
    } else if text.is_empty() || text == "not called" {
        Err("ACPI returned no result".into())
    } else {
        Ok(())
    }
}

fn decode_frame(response: &str) -> Result<Frame, String> {
    check_response(response)?;
    let body = response_text(response)
        .strip_prefix('{')
        .and_then(|body| body.strip_suffix('}'))
        .ok_or("expected a braced ACPI byte array")?;
    let mut tokens = body.split(',');
    let mut frame = [0; 32];
    for (index, slot) in frame.iter_mut().enumerate() {
        let token = tokens
            .next()
            .ok_or("ACPI response has fewer than 32 bytes")?
            .trim();
        *slot = token
            .strip_prefix("0x")
            .filter(|digits| {
                digits.len() == 2 && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
            .and_then(|digits| u8::from_str_radix(digits, 16).ok())
            .ok_or_else(|| format!("invalid ACPI response byte {index}: {token:?}"))?;
    }
    if tokens.next().is_some() {
        return Err("ACPI response has more than 32 bytes".into());
    }
    Ok(frame)
}

pub fn decode_bios(response: &str) -> Result<(u16, u32), String> {
    let frame = decode_frame(response)?;
    if frame[2..4] != [1, 2] || frame == bios_request() {
        return Err("unexpected ACPI BIOS response header".into());
    }
    let version = u16::from_le_bytes([frame[0], frame[1]]);
    let (words, _) = frame.as_chunks::<4>();
    Ok((version, u32::from_le_bytes(words[1])))
}

pub fn decode_status(response: &str) -> Result<Status, String> {
    let frame = decode_frame(response)?;
    if !frame.starts_with(&STATUS_HEADER) {
        return Err("unexpected ACPI status response header".into());
    }

    let (words, _) = frame.as_chunks::<4>();
    Ok(Status {
        cpu_c: u32::from_le_bytes(words[1]),
        gpu_c: u32::from_le_bytes(words[2]),
        cpu_rpm: u32::from_le_bytes(words[3]),
        gpu_rpm: u32::from_le_bytes(words[4]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS_RESPONSE: &str = "{0x00, 0xfa, 0x00, 0x02, 0x2b, 0x00, 0x00, 0x00, \
        0x00, 0x00, 0x00, 0x00, 0x79, 0x09, 0x00, 0x00, \
        0x1c, 0x0a, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, \
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00}";

    #[test]
    fn encodes_status_request() {
        assert_eq!(
            hex(&status_request()),
            format!("00fa0002{}", "0".repeat(56))
        );
    }

    #[test]
    fn encodes_red_led_request() {
        let settings = LedSettings {
            zone: "all".parse().unwrap(),
            color: "FF0000".parse().unwrap(),
            level: "2".parse().unwrap(),
            effect: "0".parse().unwrap(),
        };
        let (zone, frame) = led_requests(settings).next().unwrap();
        assert_eq!(zone, 6);
        assert_eq!(
            hex(&frame),
            format!("00fb0001060000000000ff02{}", "0".repeat(40))
        );
    }

    #[test]
    fn decodes_status_reply() {
        assert_eq!(
            decode_status(STATUS_RESPONSE),
            Ok(Status {
                cpu_c: 43,
                gpu_c: 0,
                cpu_rpm: 2425,
                gpu_rpm: 2588,
            })
        );
    }

    #[test]
    fn preserves_acpi_error() {
        assert_eq!(
            decode_status("Error: AE_NOT_FOUND\0"),
            Err("Error: AE_NOT_FOUND".into())
        );
    }

    #[test]
    fn accepts_nul_terminated_status_and_rejects_no_result() {
        assert_eq!(
            decode_status(&format!("{STATUS_RESPONSE}\0")),
            decode_status(STATUS_RESPONSE)
        );
        assert!(check_response("not called\0").is_err());
        assert!(check_response("").is_err());
    }

    #[test]
    fn rejects_malformed_status_reply() {
        assert!(decode_status("{0x00, 0xfa}").is_err());
        assert!(decode_status(&STATUS_RESPONSE.replacen("0xfa", "0xfb", 1)).is_err());
    }
}
