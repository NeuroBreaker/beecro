//! Screen OCR for the Pollen counter.
//!
//! The BSS HUD shows `Pollen <current>/<capacity>` in the top-centre area.
//! We capture the nested Wayland output with `grim` (PPM on stdout), crop the
//! counter relative to the screenshot size and let `tesseract` read the two
//! numbers. Only the Pollen value is inspected; the rest of the screen is
//! ignored.
//!
//! Both external tools are optional at runtime: a missing binary, a timeout
//! or unreadable text is returned as an error so the gather helper can keep
//! walking and log the problem without crashing.

use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow};

const GRIM_TIMEOUT: Duration = Duration::from_millis(2_000);
const TESSERACT_TIMEOUT: Duration = Duration::from_millis(3_000);

/// Relative crop of the Pollen counter on the HUD.
///
/// These fractions were calibrated against a 1920x1046 BSS window: the Pollen
/// text sits just right of the centre of the top bar. The fractions keep the
/// crop aligned when the window size or UI scale changes.
const POLLEN_X_START: f32 = 0.525;
const POLLEN_X_END: f32 = 0.680;
const POLLEN_Y_START: f32 = 0.0;
const POLLEN_Y_END: f32 = 0.085;

/// Current and maximum Pollen capacity as read from the HUD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pollen {
    pub current: u64,
    pub capacity: u64,
}

impl Pollen {
    /// Fill level in percent (`0.0..=100.0` for valid readings).
    pub fn percent(&self) -> f32 {
        if self.capacity == 0 {
            0.0
        } else {
            (self.current as f64 * 100.0 / self.capacity as f64) as f32
        }
    }

    /// Whether the backpack is full enough for the configured trigger.
    pub fn is_full(&self, threshold_percent: u32) -> bool {
        self.capacity > 0
            && (self.current as u128) * 100 >= (self.capacity as u128) * (threshold_percent as u128)
    }
}

/// Extract the first `current/capacity` pair from OCR output.
///
/// OCR noise around the Pollen value is expected, for example
/// `"l (™Y 0/11,708,512 ,"` or `"936,677,596 0/11,708,512 7"`.
/// Commas are treated as thousands separators.
pub fn parse_pollen(text: &str) -> Option<Pollen> {
    let chars: Vec<char> = text.chars().collect();

    for (slash, &character) in chars.iter().enumerate() {
        if character != '/' {
            continue;
        }

        // Number to the left of the slash. Skip whitespace between the number
        // and the slash, then collect digits/commas back to the token start.
        let mut left_end = slash;
        while left_end > 0 && chars[left_end - 1].is_whitespace() {
            left_end -= 1;
        }
        let mut left_start = left_end;
        while left_start > 0
            && (chars[left_start - 1].is_ascii_digit() || chars[left_start - 1] == ',')
        {
            left_start -= 1;
        }
        let current = parse_number(&chars[left_start..left_end])?;

        // Number to the right of the slash.
        let mut right_start = slash + 1;
        while right_start < chars.len() && chars[right_start].is_whitespace() {
            right_start += 1;
        }
        let mut right_end = right_start;
        while right_end < chars.len()
            && (chars[right_end].is_ascii_digit() || chars[right_end] == ',')
        {
            right_end += 1;
        }

        // Tesseract occasionally splits a long number into two tokens, for
        // example `0/11,708,51 2`. Join following numeric tokens while the
        // comma grouping is incomplete, but stop as soon as it is valid so
        // trailing noise digits are not appended.
        let mut right: Vec<char> = chars[right_start..right_end].to_vec();
        let mut cursor = right_end;
        while parse_number(&right).is_none() {
            let mut next_start = cursor;
            while next_start < chars.len() && chars[next_start].is_whitespace() {
                next_start += 1;
            }
            if next_start == cursor || next_start >= chars.len() {
                break;
            }
            let next_end = chars[next_start..]
                .iter()
                .position(|character| character.is_whitespace())
                .map(|offset| next_start + offset)
                .unwrap_or(chars.len());
            if chars[next_start..next_end]
                .iter()
                .all(|character| character.is_ascii_digit() || *character == ',')
            {
                right.extend_from_slice(&chars[next_start..next_end]);
                cursor = next_end;
            } else {
                break;
            }
        }
        let capacity = parse_number(&right)?;

        if capacity > 0 && current <= capacity {
            return Some(Pollen { current, capacity });
        }
    }

    None
}

fn parse_number(chars: &[char]) -> Option<u64> {
    if chars.is_empty() {
        return None;
    }
    let text: String = chars.iter().collect();
    let groups: Vec<&str> = text.split(',').collect();
    if groups
        .iter()
        .any(|group| group.is_empty() || !group.chars().all(|character| character.is_ascii_digit()))
    {
        return None;
    }
    if groups.len() > 1 && (groups[0].len() > 3 || groups[1..].iter().any(|group| group.len() != 3))
    {
        return None;
    }
    let digits: String = chars
        .iter()
        .filter(|character| **character != ',')
        .copied()
        .collect();
    digits.parse::<u64>().ok()
}

/// A binary PPM (`P6`) image borrowed from a byte buffer.
struct Ppm<'a> {
    width: usize,
    height: usize,
    pixels: &'a [u8],
}

fn parse_ppm(bytes: &[u8]) -> Result<Ppm<'_>> {
    let mut position = 0;
    let magic = next_ppm_token(bytes, &mut position).context("PPM is missing its magic")?;
    if magic != b"P6" {
        return Err(anyhow!(
            "unsupported PPM format {:?}",
            String::from_utf8_lossy(magic)
        ));
    }
    let width = parse_ppm_dimension(bytes, &mut position, "width")?;
    let height = parse_ppm_dimension(bytes, &mut position, "height")?;
    let max_value = parse_ppm_dimension(bytes, &mut position, "max value")?;
    if max_value != 255 {
        return Err(anyhow!("unsupported PPM max value {max_value}"));
    }
    if width == 0 || height == 0 || width > 16_384 || height > 16_384 {
        return Err(anyhow!("invalid PPM size {width}x{height}"));
    }

    // The PPM spec puts a single whitespace byte between the max value and the
    // binary pixel data. Handle CRLF line endings as a single separator too.
    if bytes.get(position) == Some(&b'\r') && bytes.get(position + 1) == Some(&b'\n') {
        position += 2;
    } else if bytes
        .get(position)
        .is_some_and(|byte| byte.is_ascii_whitespace())
    {
        position += 1;
    } else {
        return Err(anyhow!("PPM header is missing its data separator"));
    }

    let pixel_bytes = width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(3))
        .context("PPM dimensions overflow")?;
    let end = position
        .checked_add(pixel_bytes)
        .context("PPM dimensions overflow")?;
    if bytes.len() < end {
        return Err(anyhow!(
            "PPM data is truncated: need {pixel_bytes} bytes, have {}",
            bytes.len().saturating_sub(position)
        ));
    }

    Ok(Ppm {
        width,
        height,
        pixels: &bytes[position..end],
    })
}

fn next_ppm_token<'a>(bytes: &'a [u8], position: &mut usize) -> Option<&'a [u8]> {
    loop {
        while *position < bytes.len() && bytes[*position].is_ascii_whitespace() {
            *position += 1;
        }
        if bytes.get(*position) == Some(&b'#') {
            while *position < bytes.len() && bytes[*position] != b'\n' {
                *position += 1;
            }
            continue;
        }
        break;
    }
    let start = *position;
    while *position < bytes.len() && !bytes[*position].is_ascii_whitespace() {
        *position += 1;
    }
    (*position > start).then(|| &bytes[start..*position])
}

fn parse_ppm_dimension(bytes: &[u8], position: &mut usize, name: &str) -> Result<usize> {
    let token =
        next_ppm_token(bytes, position).with_context(|| format!("PPM header is missing {name}"))?;
    let text = std::str::from_utf8(token).with_context(|| format!("PPM {name} is not ASCII"))?;
    text.parse::<usize>()
        .with_context(|| format!("invalid PPM {name}: {text:?}"))
}

/// Crop the Pollen counter out of a PPM screenshot, returning a tiny PPM image
/// ready for `tesseract`. Cropping in Rust avoids an extra `grim -g` call (and
/// keeps the region independent of the nested compositor's output geometry).
pub fn crop_pollen_ppm(input: &[u8]) -> Result<Vec<u8>> {
    let ppm = parse_ppm(input)?;

    let scale = |value: usize, fraction: f32| -> usize {
        (value as f32 * fraction).round().clamp(0.0, value as f32) as usize
    };
    let x0 = scale(ppm.width, POLLEN_X_START).min(ppm.width.saturating_sub(1));
    let x1 = scale(ppm.width, POLLEN_X_END).max(x0 + 1).min(ppm.width);
    let y0 = scale(ppm.height, POLLEN_Y_START);
    let y1 = scale(ppm.height, POLLEN_Y_END).max(y0 + 1).min(ppm.height);
    let width = x1 - x0;
    let height = y1 - y0;

    let mut cropped = Vec::with_capacity(width * height * 3 + 32);
    write!(cropped, "P6\n{width} {height}\n255\n")?;
    let row_bytes = ppm.width * 3;
    for y in y0..y1 {
        let start = y * row_bytes + x0 * 3;
        cropped.extend_from_slice(&ppm.pixels[start..start + width * 3]);
    }
    Ok(cropped)
}

/// Capture the current game screen and read the Pollen counter.
pub fn capture_pollen(display: &str) -> Result<Pollen> {
    let screenshot = capture_screen(display)?;
    let cropped = crop_pollen_ppm(&screenshot)
        .context("could not crop the Pollen counter from the screenshot")?;
    let text = run_tesseract(&cropped).context("tesseract could not read the Pollen counter")?;
    parse_pollen(&text).ok_or_else(|| {
        anyhow!(
            "OCR output did not contain a Pollen count: {:?}",
            text.trim()
        )
    })
}

fn capture_screen(display: &str) -> Result<Vec<u8>> {
    let mut command = Command::new("grim");
    command
        .args(["-t", "ppm", "-"])
        .env("WAYLAND_DISPLAY", display);
    let output = run_with_timeout(command, None, GRIM_TIMEOUT)
        .context("could not capture the screen with grim")?;
    Ok(output)
}

fn run_tesseract(image: &[u8]) -> Result<String> {
    let mut command = Command::new("tesseract");
    command.args([
        "stdin",
        "stdout",
        "--psm",
        "7",
        "-l",
        "eng",
        "-c",
        "tessedit_char_whitelist=0123456789,/",
    ]);
    let output = run_with_timeout(command, Some(image.to_vec()), TESSERACT_TIMEOUT)
        .context("could not run tesseract")?;
    Ok(String::from_utf8_lossy(&output).into_owned())
}

/// Run a short-lived helper process with a timeout.
///
/// `stdin_data` is written from a separate thread so a full pipe can never
/// deadlock the parent; stdout/stderr are drained concurrently for the same
/// reason. A hung tool is killed after `timeout`.
fn run_with_timeout(
    mut command: Command,
    stdin_data: Option<Vec<u8>>,
    timeout: Duration,
) -> Result<Vec<u8>> {
    command
        .stdin(if stdin_data.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let program = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .spawn()
        .with_context(|| format!("could not start {program}"))?;

    let writer = if let Some(bytes) = stdin_data {
        let mut stdin = child.stdin.take().context("child stdin was not piped")?;
        Some(thread::spawn(move || {
            let _ = stdin.write_all(&bytes);
            let _ = stdin.flush();
        }))
    } else {
        None
    };

    let mut stdout = child.stdout.take().context("child stdout was not piped")?;
    let mut stderr = child.stderr.take().context("child stderr was not piped")?;
    let stdout_reader = thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = stdout.read_to_end(&mut buffer);
        buffer
    });
    let stderr_reader = thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = stderr.read_to_end(&mut buffer);
        buffer
    });

    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() >= deadline => {
                timed_out = true;
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => thread::sleep(Duration::from_millis(10)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error).with_context(|| format!("could not wait for {program}"));
            }
        }
    };

    if let Some(writer) = writer {
        let _ = writer.join();
    }
    let stdout = stdout_reader.join().unwrap_or_default();
    let stderr = stderr_reader.join().unwrap_or_default();

    if timed_out {
        return Err(anyhow!(
            "{program} timed out after {} ms",
            timeout.as_millis()
        ));
    }

    let status = status.context("child exited without a status")?;
    if !status.success() {
        let message = String::from_utf8_lossy(&stderr);
        return Err(anyhow!(
            "{program} exited with {status}: {}",
            message.trim()
        ));
    }
    Ok(stdout)
}

#[cfg(test)]
mod tests {
    use super::{Pollen, crop_pollen_ppm, parse_pollen, parse_ppm};

    #[test]
    fn parses_clean_and_noisy_pollen_counts() {
        let zero = Pollen {
            current: 0,
            capacity: 11_708_512,
        };
        assert_eq!(parse_pollen("0/11,708,512"), Some(zero));
        assert_eq!(parse_pollen("0/11,708,512 l"), Some(zero));
        assert_eq!(parse_pollen("l (™Y 0/11,708,512 ,"), Some(zero));
        assert_eq!(parse_pollen("936,677,596 0/11,708,512 7 1"), Some(zero));
        assert_eq!(parse_pollen("0\n/\n11,708,512"), Some(zero));
        assert_eq!(parse_pollen("0/11,708,51 2"), Some(zero));
        assert_eq!(parse_pollen("0/11,708,512 3"), Some(zero));
    }

    #[test]
    fn percent_and_full_threshold() {
        let zero = Pollen {
            current: 0,
            capacity: 11_708_512,
        };
        assert_eq!(zero.percent(), 0.0);
        assert!(!zero.is_full(100));

        let full = Pollen {
            current: 11_708_512,
            capacity: 11_708_512,
        };
        assert_eq!(full.percent(), 100.0);
        assert!(full.is_full(100));
        assert!(full.is_full(95));

        let near_full = Pollen {
            current: 11_191_130,
            capacity: 11_708_512,
        };
        assert!(near_full.is_full(95));
        assert!(!near_full.is_full(100));

        let almost = Pollen {
            current: 11_708_511,
            capacity: 11_708_512,
        };
        assert!(!almost.is_full(100));
    }

    #[test]
    fn rejects_noise_without_valid_pair() {
        assert_eq!(parse_pollen(""), None);
        assert_eq!(parse_pollen("0123456"), None);
        assert_eq!(parse_pollen("1/"), None);
        assert_eq!(parse_pollen("/5"), None);
        assert_eq!(parse_pollen("10/5"), None);
        assert_eq!(parse_pollen("123/abc"), None);
        assert_eq!(parse_pollen("1,000/999"), None);
        assert_eq!(parse_pollen("0/11,708,51"), None);
        assert_eq!(parse_pollen("0/11,708,51271"), None);
        assert_eq!(parse_pollen("0/11,,708"), None);
    }

    #[test]
    fn crops_pollen_region_relative_to_image_size() {
        let width = 200;
        let height = 100;
        let header = format!("P6\n{width} {height}\n255\n");
        let mut image = header.into_bytes();
        // Encode x and y in the pixel channels so the crop can be checked.
        for y in 0..height {
            for x in 0..width {
                image.push(x as u8);
                image.push(y as u8);
                image.push(7);
            }
        }

        let cropped = crop_pollen_ppm(&image).unwrap();
        let ppm = parse_ppm(&cropped).unwrap();
        // x: 0.525*200=105 .. 0.680*200=136 (31 px)
        // y: 0 .. 0.085*100=8.5 rounded to 9 (9 px)
        assert_eq!((ppm.width, ppm.height), (31, 9));
        assert_eq!(&ppm.pixels[..3], &[105, 0, 7]);
        assert_eq!(&ppm.pixels[ppm.pixels.len() - 3..], &[135, 8, 7]);
    }

    #[test]
    fn ppm_parser_accepts_comments_and_crlf() {
        let mut input = b"P6\r\n# screenshot\n4 2\r\n255\r\n".to_vec();
        input.extend(std::iter::repeat_n(0_u8, 4 * 2 * 3));
        let ppm = parse_ppm(&input).unwrap();
        assert_eq!((ppm.width, ppm.height), (4, 2));
        assert!(parse_ppm(b"P3\n4 2\n255\n").is_err());
        assert!(parse_ppm(b"P6\n4 2\n255\n").is_err());
    }
}
