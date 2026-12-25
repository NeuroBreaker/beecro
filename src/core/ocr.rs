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
const OCR_THRESHOLDS: [u8; 2] = [170, 200];

/// Relative crop of the Pollen counter on the HUD.
///
/// These fractions were calibrated against a 1920x1046 BSS window: the Pollen
/// value sits just right of the centre of the top bar. The crop stays inside
/// the counter bar so banners and the optional `(+.../sec)` rate next to it do
/// not confuse tesseract.
const POLLEN_X_START: f32 = 0.5307;
const POLLEN_X_END: f32 = 0.6100;
const POLLEN_Y_START: f32 = 0.025;
const POLLEN_Y_END: f32 = 0.052;

/// Upscale factor and white border used to give tesseract clean, black-on-white
/// digits. The raw HUD text is too small and sits on coloured backgrounds that
/// tesseract often reads as an empty image.
const OCR_SCALE: usize = 3;
const OCR_MARGIN: usize = 6;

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
            ((self.current as f64 * 100.0 / self.capacity as f64) as f32).min(100.0)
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
        let Some(current) = parse_number(&chars[left_start..left_end]) else {
            continue;
        };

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
        let Some(capacity) = parse_number(&right) else {
            continue;
        };

        // A misread digit can make OCR report current > capacity. It is still
        // a valid Pollen reading and should count as full, not discard OCR.
        if capacity > 0 {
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
pub(crate) struct Ppm<'a> {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) pixels: &'a [u8],
}

pub(crate) fn parse_ppm(bytes: &[u8]) -> Result<Ppm<'_>> {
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

/// Crop the Pollen value out of a PPM screenshot, upscale it and turn bright
/// text into black-on-white pixels ready for `tesseract`.
///
/// The crop uses the minimum RGB channel as brightness so both the coloured
/// progress bar and the white digits separate reliably.
pub fn prepare_pollen_ppm(input: &[u8], threshold: u8) -> Result<Vec<u8>> {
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

    let mut gray = Vec::with_capacity(width * height);
    for y in y0..y1 {
        for x in x0..x1 {
            let pixel = (y * ppm.width + x) * 3;
            let r = ppm.pixels[pixel];
            let g = ppm.pixels[pixel + 1];
            let b = ppm.pixels[pixel + 2];
            gray.push(r.min(g).min(b));
        }
    }

    let scaled_width = width * OCR_SCALE;
    let scaled_height = height * OCR_SCALE;
    let out_width = scaled_width + OCR_MARGIN * 2;
    let out_height = scaled_height + OCR_MARGIN * 2;
    let mut pixels = vec![255_u8; out_width * out_height * 3];
    let sample = |x: usize, y: usize| gray[y * width + x] as f32;

    for dy in 0..scaled_height {
        let source_y = ((dy as f32 + 0.5) / OCR_SCALE as f32 - 0.5).clamp(0.0, (height - 1) as f32);
        let top = source_y.floor() as usize;
        let bottom = (top + 1).min(height - 1);
        let fy = source_y - top as f32;
        for dx in 0..scaled_width {
            let source_x =
                ((dx as f32 + 0.5) / OCR_SCALE as f32 - 0.5).clamp(0.0, (width - 1) as f32);
            let left = source_x.floor() as usize;
            let right = (left + 1).min(width - 1);
            let fx = source_x - left as f32;
            let upper = sample(left, top) * (1.0 - fx) + sample(right, top) * fx;
            let lower = sample(left, bottom) * (1.0 - fx) + sample(right, bottom) * fx;
            let brightness = upper * (1.0 - fy) + lower * fy;
            let ink = if brightness > threshold as f32 {
                0
            } else {
                255
            };
            let pixel = ((OCR_MARGIN + dy) * out_width + OCR_MARGIN + dx) * 3;
            pixels[pixel] = ink;
            pixels[pixel + 1] = ink;
            pixels[pixel + 2] = ink;
        }
    }

    let mut prepared = Vec::with_capacity(pixels.len() + 32);
    write!(prepared, "P6\n{out_width} {out_height}\n255\n")?;
    prepared.extend_from_slice(&pixels);
    Ok(prepared)
}

const RED_CANNON_WIDTH: usize = 27;
const RED_CANNON_HEIGHT: usize = 12;
const PROMPT_COLOR: [u8; 3] = [247, 255, 249];
const RED_CANNON_TOLERANCE: u8 = 2;
/// Top-centre banner region shared by the cannon and hive prompts, centered
/// for the same 1920-wide BSS HUD as the Pollen and buff crops.
const PROMPT_REGION: &str = "760,0 400x140";

/// Natro Macro `makehoney.png` / `collectpollen.png`: white pixels of the
/// top-centre hive prompt, bit `x` set for each required pixel in a row.
const MAKE_HONEY_WIDTH: usize = 25;
const MAKE_HONEY_ROWS: [u64; 14] = [
    0x1c00007, 0x1c00007, 0x1c00007, 0x1c1ff87, 0x1c1fe07, 0x1c07e07, 0x1c07c07, 0x1c01807,
    0x1c01807, 0x1c01807, 0x1c01807, 0x1c01007, 0x1c00007, 0x1c00007,
];
const COLLECT_POLLEN_WIDTH: usize = 42;
const COLLECT_POLLEN_ROWS: [u64; 17] = [
    0x01ff8000000,
    0x20008000000,
    0x20008000000,
    0x20008000000,
    0x20008000000,
    0x20008003fff,
    0x200080041c1,
    0x203f8004081,
    0x20008004081,
    0x20008004081,
    0x20008004081,
    0x20008004081,
    0x20008004081,
    0x20008004081,
    0x20008004081,
    0x20008004081,
    0x20008004081,
];

fn red_cannon_template_pixel(x: usize, y: usize) -> bool {
    matches!(x, 0 | 1 | 17 | 18 | 25 | 26) || ((2..=6).contains(&x) && matches!(y, 2 | 3))
}

/// Detect the white-on-red cannon prompt in the top-centre HUD banner.
///
/// The mask is Natro Macro's `redcannon.png`: transparent pixels are ignored
/// and the required white pixels must match within the same tolerance Natro
/// uses (2 per channel). Searching the centre 400x140 px of the screen keeps
/// the check independent of the rest of the field.
fn red_cannon_visible_in_ppm(ppm: &Ppm) -> bool {
    let left = (ppm.width / 2).saturating_sub(200);
    let right = (ppm.width / 2 + 200).min(ppm.width);
    let bottom = 140.min(ppm.height);
    if right < left + RED_CANNON_WIDTH || bottom < RED_CANNON_HEIGHT {
        return false;
    }

    for top in 0..=bottom - RED_CANNON_HEIGHT {
        for x in left..=right - RED_CANNON_WIDTH {
            let mut matched = true;
            'candidate: for dy in 0..RED_CANNON_HEIGHT {
                for dx in 0..RED_CANNON_WIDTH {
                    if !red_cannon_template_pixel(dx, dy) {
                        continue;
                    }
                    let pixel = ((top + dy) * ppm.width + x + dx) * 3;
                    for (channel, expected) in PROMPT_COLOR.iter().enumerate() {
                        if ppm.pixels[pixel + channel].abs_diff(*expected) > RED_CANNON_TOLERANCE {
                            matched = false;
                            break 'candidate;
                        }
                    }
                }
            }
            if matched {
                return true;
            }
        }
    }
    false
}

/// Capture the top-centre banner and check for the cannon prompt.
pub fn red_cannon_visible(display: &str) -> Result<bool> {
    let screenshot = capture_region(display, PROMPT_REGION)?;
    let ppm = parse_ppm(&screenshot)?;
    Ok(red_cannon_visible_in_ppm(&ppm))
}

/// Detect Natro's hive prompt (`Make Honey` or `Collect Pollen`) in the
/// top-centre HUD banner so walking back can stop at the player's own hive.
fn prompt_template_visible_in_ppm(ppm: &Ppm, width: usize, height: usize, rows: &[u64]) -> bool {
    let left = (ppm.width / 2).saturating_sub(200);
    let right = (ppm.width / 2 + 200).min(ppm.width);
    let bottom = 140.min(ppm.height);
    if right < left + width || bottom < height {
        return false;
    }

    for top in 0..=bottom - height {
        for x in left..=right - width {
            let mut matched = true;
            'candidate: for (dy, row) in rows.iter().enumerate() {
                for dx in 0..width {
                    if row & (1_u64 << dx) == 0 {
                        continue;
                    }
                    let pixel = ((top + dy) * ppm.width + x + dx) * 3;
                    for (channel, expected) in PROMPT_COLOR.iter().enumerate() {
                        if ppm.pixels[pixel + channel].abs_diff(*expected) > RED_CANNON_TOLERANCE {
                            matched = false;
                            break 'candidate;
                        }
                    }
                }
            }
            if matched {
                return true;
            }
        }
    }
    false
}

fn hive_prompt_visible_in_ppm(ppm: &Ppm) -> bool {
    prompt_template_visible_in_ppm(ppm, MAKE_HONEY_WIDTH, 14, &MAKE_HONEY_ROWS)
        || prompt_template_visible_in_ppm(ppm, COLLECT_POLLEN_WIDTH, 17, &COLLECT_POLLEN_ROWS)
}

/// Capture the top-centre banner and check for the hive prompt.
pub fn hive_prompt_visible(display: &str) -> Result<bool> {
    let screenshot = capture_region(display, PROMPT_REGION)?;
    let ppm = parse_ppm(&screenshot)?;
    Ok(hive_prompt_visible_in_ppm(&ppm))
}

/// Capture the current game screen and read the Pollen counter.
pub fn capture_pollen(display: &str) -> Result<Pollen> {
    let screenshot = capture_screen(display)?;
    let mut last_text = String::new();
    let mut last_error = None;

    for threshold in OCR_THRESHOLDS {
        let prepared = prepare_pollen_ppm(&screenshot, threshold)
            .context("could not prepare the Pollen counter from the screenshot")?;
        match run_tesseract(&prepared) {
            Ok(text) => {
                if let Some(pollen) = parse_pollen(&text) {
                    return Ok(pollen);
                }
                last_text = text;
            }
            Err(error) => last_error = Some(error),
        }
    }

    if let Some(error) = last_error {
        return Err(error).context("tesseract could not read the Pollen counter");
    }
    Err(anyhow!(
        "OCR output did not contain a Pollen count: {:?}",
        last_text.trim()
    ))
}

pub(crate) fn capture_screen(display: &str) -> Result<Vec<u8>> {
    capture_grim(display, None)
}

fn capture_region(display: &str, geometry: &str) -> Result<Vec<u8>> {
    capture_grim(display, Some(geometry))
}

fn capture_grim(display: &str, geometry: Option<&str>) -> Result<Vec<u8>> {
    let mut command = Command::new("grim");
    command.args(["-t", "ppm"]);
    if let Some(geometry) = geometry {
        command.args(["-g", geometry]);
    }
    command.arg("-").env("WAYLAND_DISPLAY", display);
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
    use super::{
        OCR_MARGIN, OCR_SCALE, Pollen, hive_prompt_visible_in_ppm, parse_pollen, parse_ppm,
        prepare_pollen_ppm, red_cannon_template_pixel, red_cannon_visible_in_ppm,
    };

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
        assert_eq!(parse_pollen("/ 0/11,708,512 1"), Some(zero));

        let overfull = Pollen {
            current: 24_147_501,
            capacity: 20_739_430,
        };
        assert_eq!(parse_pollen("24,147,501/20,739,430"), Some(overfull));
        assert_eq!(overfull.percent(), 100.0);
        assert!(overfull.is_full(100));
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
        assert_eq!(
            parse_pollen("10/5"),
            Some(Pollen {
                current: 10,
                capacity: 5
            })
        );
        assert_eq!(parse_pollen("123/abc"), None);
        assert_eq!(
            parse_pollen("1,000/999"),
            Some(Pollen {
                current: 1000,
                capacity: 999
            })
        );
        assert_eq!(parse_pollen("0/11,708,51"), None);
        assert_eq!(parse_pollen("0/11,708,51271"), None);
        assert_eq!(parse_pollen("0/11,,708"), None);
    }

    #[test]
    fn prepares_pollen_region_for_ocr() {
        let width = 200;
        let height = 100;
        let header = format!("P6\n{width} {height}\n255\n");
        let mut image = header.into_bytes();
        // Dark background with a tiny white patch inside the Pollen value.
        for y in 0..height {
            for x in 0..width {
                let bright = (106..110).contains(&x) && (3..5).contains(&y);
                let value = if bright { 255 } else { 40 };
                image.extend_from_slice(&[value, value, value]);
            }
        }

        let prepared = prepare_pollen_ppm(&image, 170).unwrap();
        let ppm = parse_ppm(&prepared).unwrap();
        // x: 0.5307*200=106.14 .. 0.6100*200=122 (16 px)
        // y: 0.025*100=2.5 rounded to 3 .. 0.052*100=5.2 rounded to 5 (2 px)
        let expected_width = 16 * OCR_SCALE + OCR_MARGIN * 2;
        let expected_height = 2 * OCR_SCALE + OCR_MARGIN * 2;
        assert_eq!((ppm.width, ppm.height), (expected_width, expected_height));
        // The outer border is white and the bright patch became black ink.
        assert_eq!(&ppm.pixels[..3], &[255, 255, 255]);
        let ink_start = (OCR_MARGIN * expected_width + OCR_MARGIN) * 3;
        assert_eq!(&ppm.pixels[ink_start..ink_start + 3], &[0, 0, 0]);
    }

    #[test]
    fn detects_red_cannon_prompt() {
        let width = 400;
        let height = 140;
        let mut image = format!("P6\n{width} {height}\n255\n").into_bytes();
        image.extend(std::iter::repeat_n(0_u8, width * height * 3));
        let ppm = parse_ppm(&image).unwrap();
        assert!(!red_cannon_visible_in_ppm(&ppm));

        let origin_x = 120;
        let origin_y = 40;
        let data_start = image.len() - width * height * 3;
        for dy in 0..super::RED_CANNON_HEIGHT {
            for dx in 0..super::RED_CANNON_WIDTH {
                if red_cannon_template_pixel(dx, dy) {
                    let pixel = data_start + ((origin_y + dy) * width + origin_x + dx) * 3;
                    image[pixel..pixel + 3].copy_from_slice(&super::PROMPT_COLOR);
                }
            }
        }
        let ppm = parse_ppm(&image).unwrap();
        assert!(red_cannon_visible_in_ppm(&ppm));
    }

    #[test]
    fn detects_hive_prompts() {
        let width = 400;
        let height = 140;
        let mut image = format!("P6\n{width} {height}\n255\n").into_bytes();
        image.extend(std::iter::repeat_n(0_u8, width * height * 3));
        let ppm = parse_ppm(&image).unwrap();
        assert!(!hive_prompt_visible_in_ppm(&ppm));

        for (template_width, template_height, rows) in [
            (super::MAKE_HONEY_WIDTH, 14, &super::MAKE_HONEY_ROWS[..]),
            (
                super::COLLECT_POLLEN_WIDTH,
                17,
                &super::COLLECT_POLLEN_ROWS[..],
            ),
        ] {
            let origin_x = 150;
            let origin_y = 40;
            let data_start = image.len() - width * height * 3;
            for (dy, row) in rows.iter().enumerate() {
                for dx in 0..template_width {
                    if row & (1_u64 << dx) != 0 {
                        let pixel = data_start + ((origin_y + dy) * width + origin_x + dx) * 3;
                        image[pixel..pixel + 3].copy_from_slice(&super::PROMPT_COLOR);
                    }
                }
            }
            let ppm = parse_ppm(&image).unwrap();
            assert!(hive_prompt_visible_in_ppm(&ppm));
            // Clear it again for the next template.
            for y in origin_y..origin_y + template_height {
                for x in origin_x..origin_x + template_width {
                    let pixel = data_start + (y * width + x) * 3;
                    image[pixel..pixel + 3].fill(0);
                }
            }
        }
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
