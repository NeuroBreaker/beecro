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
    io::{Cursor, Read, Write},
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

/// Match one OCR text line inside a screenshot rectangle. Used for inventory
/// item titles because the Natro PNG text templates do not match the
/// mocktail text renderer (their glyph widths differ by a few percent).
pub(crate) fn find_text_line_in_ppm(
    ppm: &Ppm,
    region: SearchRegion,
    target: &str,
) -> Result<Option<(usize, usize)>> {
    let x0 = region.x.min(ppm.width);
    let y0 = region.y.min(ppm.height);
    let width = region.width.min(ppm.width.saturating_sub(x0));
    let height = region.height.min(ppm.height.saturating_sub(y0));
    if width == 0 || height == 0 {
        return Ok(None);
    }
    let mut cropped = Vec::with_capacity(width * height * 3 + 32);
    write!(cropped, "P6\n{width} {height}\n255\n")?;
    for y in y0..y0 + height {
        let start = (y * ppm.width + x0) * 3;
        cropped.extend_from_slice(&ppm.pixels[start..start + width * 3]);
    }
    let tsv = run_tesseract_tsv(&cropped)?;
    Ok(find_line_in_tsv(&tsv, target).map(|(left, top)| (x0 + left, y0 + top)))
}

fn normalize_ocr_text(text: &str) -> String {
    text.chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

fn find_line_in_tsv(tsv: &str, target: &str) -> Option<(usize, usize)> {
    let mut lines: std::collections::BTreeMap<(u32, u32, u32), (usize, usize, String)> =
        std::collections::BTreeMap::new();
    for row in tsv.lines() {
        let fields: Vec<&str> = row.split('\t').collect();
        if fields.len() < 12 || fields[0] != "5" {
            continue;
        }
        let Ok(block) = fields[2].parse::<u32>() else {
            continue;
        };
        let Ok(paragraph) = fields[3].parse::<u32>() else {
            continue;
        };
        let Ok(line) = fields[4].parse::<u32>() else {
            continue;
        };
        let Ok(left) = fields[6].parse::<usize>() else {
            continue;
        };
        let Ok(top) = fields[7].parse::<usize>() else {
            continue;
        };
        let entry = lines
            .entry((block, paragraph, line))
            .or_insert_with(|| (left, top, String::new()));
        entry.0 = entry.0.min(left);
        entry.1 = entry.1.min(top);
        if !entry.2.is_empty() {
            entry.2.push(' ');
        }
        entry.2.push_str(fields[11]);
    }
    let wanted = normalize_ocr_text(target);
    lines
        .values()
        .find(|(_, _, text)| normalize_ocr_text(text) == wanted)
        .map(|(left, top, _)| (*left, *top))
}

fn run_tesseract_tsv(image: &[u8]) -> Result<String> {
    let mut command = Command::new("tesseract");
    command.args(["stdin", "stdout", "--psm", "6", "-l", "eng", "tsv"]);
    let output = run_with_timeout(command, Some(image.to_vec()), TESSERACT_TIMEOUT)
        .context("could not run tesseract")?;
    Ok(String::from_utf8_lossy(&output).into_owned())
}

pub(crate) fn capture_screen(display: &str) -> Result<Vec<u8>> {
    capture_grim(display, None)
}

fn capture_region(display: &str, geometry: &str) -> Result<Vec<u8>> {
    capture_grim(display, Some(geometry))
}

/// Capture a sub-rectangle of the nested output as PPM bytes.
pub(crate) fn capture_region_ppm(
    display: &str,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> Result<Vec<u8>> {
    let geometry = format!("{x},{y} {width}x{height}");
    capture_region(display, &geometry)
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

/// Pixel rectangle in screenshot coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SearchRegion {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

impl SearchRegion {
    pub fn full(width: usize, height: usize) -> Self {
        Self {
            x: 0,
            y: 0,
            width,
            height,
        }
    }
}

struct Template {
    width: usize,
    height: usize,
    /// Opaque template pixels as `(dx, dy, rgb)`.
    opaque: Vec<(usize, usize, [u8; 3])>,
}

fn template_png(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "3Planters.png" => include_bytes!("../../resources/images/3Planters.PNG"),
        "planteralready.png" => include_bytes!("../../resources/images/planteralready.PNG"),
        "standing.png" => include_bytes!("../../resources/images/standing.png"),
        "e_button.png" => include_bytes!("../../resources/images/e_button.png"),
        "e_button_prompt.png" => {
            include_bytes!("../../resources/images/general/prompt_e_button.png")
        }
        "yes.png" => include_bytes!("../../resources/images/general/yes.png"),
        "no.png" => include_bytes!("../../resources/images/general/no.png"),
        "item.png" => include_bytes!("../../resources/images/inventory/item.png"),
        "glitter.png" => include_bytes!("../../resources/images/inventory/glitter.png"),
        "PlasticPlanter.png" => {
            include_bytes!("../../resources/images/inventory/PlasticPlanter.png")
        }
        "CandyPlanter.png" => include_bytes!("../../resources/images/inventory/CandyPlanter.png"),
        "BlueClayPlanter.png" => {
            include_bytes!("../../resources/images/inventory/BlueClayPlanter.png")
        }
        "RedClayPlanter.png" => {
            include_bytes!("../../resources/images/inventory/RedClayPlanter.png")
        }
        "TackyPlanter.png" => include_bytes!("../../resources/images/inventory/TackyPlanter.png"),
        "PesticidePlanter.png" => {
            include_bytes!("../../resources/images/inventory/PesticidePlanter.png")
        }
        "HeatTreatedPlanter.png" => {
            include_bytes!("../../resources/images/inventory/HeatTreatedPlanter.png")
        }
        "HydroponicPlanter.png" => {
            include_bytes!("../../resources/images/inventory/HydroponicPlanter.png")
        }
        "PetalPlanter.png" => include_bytes!("../../resources/images/inventory/PetalPlanter.png"),
        "PlanterOfPlenty.png" => {
            include_bytes!("../../resources/images/inventory/PlanterOfPlenty.png")
        }
        "PaperPlanter.png" => include_bytes!("../../resources/images/inventory/PaperPlanter.png"),
        "TicketPlanter.png" => include_bytes!("../../resources/images/inventory/TicketPlanter.png"),
        "itemmenu.png" => include_bytes!("../../resources/images/general/itemmenu.png"),
        "questlog.png" => include_bytes!("../../resources/images/general/questlog.png"),
        "beemenu.png" => include_bytes!("../../resources/images/general/beemenu.png"),
        "badgelist.png" => include_bytes!("../../resources/images/general/badgelist.png"),
        "settingsmenu.png" => include_bytes!("../../resources/images/general/settingsmenu.png"),
        "shopmenu.png" => include_bytes!("../../resources/images/general/shopmenu.png"),
        "CancelCraft.png" => include_bytes!("../../resources/images/general/CancelCraft.png"),
        "EndCraftG.png" => include_bytes!("../../resources/images/general/EndCraftG.png"),
        "EndCraftR.png" => include_bytes!("../../resources/images/general/EndCraftR.png"),
        "NoItems.png" => include_bytes!("../../resources/images/general/NoItems.png"),
        "dialog.png" => include_bytes!("../../resources/images/general/dialog.png"),
        "BlueExtractB.png" => include_bytes!("../../resources/images/blender/BlueExtractB.png"),
        "CausticWaxB.png" => include_bytes!("../../resources/images/blender/CausticWaxB.png"),
        "EnzymesB.png" => include_bytes!("../../resources/images/blender/EnzymesB.png"),
        "FieldDiceB.png" => include_bytes!("../../resources/images/blender/FieldDiceB.png"),
        "GlitterB.png" => include_bytes!("../../resources/images/blender/GlitterB.png"),
        "GlueB.png" => include_bytes!("../../resources/images/blender/GlueB.png"),
        "GumdropsB.png" => include_bytes!("../../resources/images/blender/GumdropsB.png"),
        "HardWaxB.png" => include_bytes!("../../resources/images/blender/HardWaxB.png"),
        "LoadedDiceB.png" => include_bytes!("../../resources/images/blender/LoadedDiceB.png"),
        "MoonCharmsB.png" => include_bytes!("../../resources/images/blender/MoonCharmsB.png"),
        "OilB.png" => include_bytes!("../../resources/images/blender/OilB.png"),
        "PurplePotionB.png" => include_bytes!("../../resources/images/blender/PurplePotionB.png"),
        "RedExtractB.png" => include_bytes!("../../resources/images/blender/RedExtractB.png"),
        "SmoothDiceB.png" => include_bytes!("../../resources/images/blender/SmoothDiceB.png"),
        "SoftWaxB.png" => include_bytes!("../../resources/images/blender/SoftWaxB.png"),
        "StarJellyB.png" => include_bytes!("../../resources/images/blender/StarJellyB.png"),
        "SuperSmoothieB.png" => {
            include_bytes!("../../resources/images/blender/SuperSmoothieB.png")
        }
        "SwirledWaxB.png" => include_bytes!("../../resources/images/blender/SwirledWaxB.png"),
        "TropicalDrinkB.png" => include_bytes!("../../resources/images/blender/TropicalDrinkB.png"),
        "TurpentineB.png" => include_bytes!("../../resources/images/blender/TurpentineB.png"),
        "AntPass.png" => include_bytes!("../../resources/images/shrine/AntPass.png"),
        "BlueExtract.png" => include_bytes!("../../resources/images/shrine/BlueExtract.png"),
        "Blueberry.png" => include_bytes!("../../resources/images/shrine/Blueberry.png"),
        "CausticWax.png" => include_bytes!("../../resources/images/shrine/CausticWax.png"),
        "CloudVial.png" => include_bytes!("../../resources/images/shrine/CloudVial.png"),
        "Enzymes.png" => include_bytes!("../../resources/images/shrine/Enzymes.png"),
        "FieldDice.png" => include_bytes!("../../resources/images/shrine/FieldDice.png"),
        "Glitter.png" => include_bytes!("../../resources/images/shrine/Glitter.png"),
        "Glue.png" => include_bytes!("../../resources/images/shrine/Glue.png"),
        "Gumdrops.png" => include_bytes!("../../resources/images/shrine/Gumdrops.png"),
        "HardWax.png" => include_bytes!("../../resources/images/shrine/HardWax.png"),
        "LoadedDice.png" => include_bytes!("../../resources/images/shrine/LoadedDice.png"),
        "MoonCharms.png" => include_bytes!("../../resources/images/shrine/MoonCharms.png"),
        "Oil.png" => include_bytes!("../../resources/images/shrine/Oil.png"),
        "Pineapple.png" => include_bytes!("../../resources/images/shrine/Pineapple.png"),
        "PurplePotion.png" => include_bytes!("../../resources/images/shrine/PurplePotion.png"),
        "RedExtract.png" => include_bytes!("../../resources/images/shrine/RedExtract.png"),
        "SmoothDice.png" => include_bytes!("../../resources/images/shrine/SmoothDice.png"),
        "SoftWax.png" => include_bytes!("../../resources/images/shrine/SoftWax.png"),
        "Starjelly.png" => include_bytes!("../../resources/images/shrine/Starjelly.png"),
        "Strawberry.png" => include_bytes!("../../resources/images/shrine/Strawberry.png"),
        "Sunflower.png" => include_bytes!("../../resources/images/shrine/Sunflower.png"),
        "SwirledWax.png" => include_bytes!("../../resources/images/shrine/SwirledWax.png"),
        "TropicalDrink.png" => include_bytes!("../../resources/images/shrine/TropicalDrink.png"),
        "Turpentine.png" => include_bytes!("../../resources/images/shrine/Turpentine.png"),
        "boost_bamboo0.png" => include_bytes!("../../resources/images/boost/boost_bamboo0.png"),
        "boost_bamboo1.png" => include_bytes!("../../resources/images/boost/boost_bamboo1.png"),
        "boost_bamboo3.png" => include_bytes!("../../resources/images/boost/boost_bamboo3.png"),
        "boost_blueflower0.png" => {
            include_bytes!("../../resources/images/boost/boost_blueflower0.png")
        }
        "boost_blueflower1.png" => {
            include_bytes!("../../resources/images/boost/boost_blueflower1.png")
        }
        "boost_blueflower3.png" => {
            include_bytes!("../../resources/images/boost/boost_blueflower3.png")
        }
        "boost_cactus0.png" => include_bytes!("../../resources/images/boost/boost_cactus0.png"),
        "boost_cactus1.png" => include_bytes!("../../resources/images/boost/boost_cactus1.png"),
        "boost_cactus3.png" => include_bytes!("../../resources/images/boost/boost_cactus3.png"),
        "boost_clover0.png" => include_bytes!("../../resources/images/boost/boost_clover0.png"),
        "boost_clover1.png" => include_bytes!("../../resources/images/boost/boost_clover1.png"),
        "boost_clover3.png" => include_bytes!("../../resources/images/boost/boost_clover3.png"),
        "boost_coconut0.png" => include_bytes!("../../resources/images/boost/boost_coconut0.png"),
        "boost_coconut1.png" => include_bytes!("../../resources/images/boost/boost_coconut1.png"),
        "boost_coconut3.png" => include_bytes!("../../resources/images/boost/boost_coconut3.png"),
        "boost_dandelion0.png" => {
            include_bytes!("../../resources/images/boost/boost_dandelion0.png")
        }
        "boost_dandelion1.png" => {
            include_bytes!("../../resources/images/boost/boost_dandelion1.png")
        }
        "boost_dandelion3.png" => {
            include_bytes!("../../resources/images/boost/boost_dandelion3.png")
        }
        "boost_mountaintop0.png" => {
            include_bytes!("../../resources/images/boost/boost_mountaintop0.png")
        }
        "boost_mountaintop1.png" => {
            include_bytes!("../../resources/images/boost/boost_mountaintop1.png")
        }
        "boost_mountaintop3.png" => {
            include_bytes!("../../resources/images/boost/boost_mountaintop3.png")
        }
        "boost_mushroom0.png" => include_bytes!("../../resources/images/boost/boost_mushroom0.png"),
        "boost_mushroom1.png" => include_bytes!("../../resources/images/boost/boost_mushroom1.png"),
        "boost_mushroom3.png" => include_bytes!("../../resources/images/boost/boost_mushroom3.png"),
        "boost_pepper0.png" => include_bytes!("../../resources/images/boost/boost_pepper0.png"),
        "boost_pepper1.png" => include_bytes!("../../resources/images/boost/boost_pepper1.png"),
        "boost_pepper3.png" => include_bytes!("../../resources/images/boost/boost_pepper3.png"),
        "boost_pineapple0.png" => {
            include_bytes!("../../resources/images/boost/boost_pineapple0.png")
        }
        "boost_pineapple1.png" => {
            include_bytes!("../../resources/images/boost/boost_pineapple1.png")
        }
        "boost_pineapple3.png" => {
            include_bytes!("../../resources/images/boost/boost_pineapple3.png")
        }
        "boost_pinetree0.png" => include_bytes!("../../resources/images/boost/boost_pinetree0.png"),
        "boost_pinetree1.png" => include_bytes!("../../resources/images/boost/boost_pinetree1.png"),
        "boost_pinetree3.png" => include_bytes!("../../resources/images/boost/boost_pinetree3.png"),
        "boost_pumpkin0.png" => include_bytes!("../../resources/images/boost/boost_pumpkin0.png"),
        "boost_pumpkin1.png" => include_bytes!("../../resources/images/boost/boost_pumpkin1.png"),
        "boost_pumpkin3.png" => include_bytes!("../../resources/images/boost/boost_pumpkin3.png"),
        "boost_rose0.png" => include_bytes!("../../resources/images/boost/boost_rose0.png"),
        "boost_rose1.png" => include_bytes!("../../resources/images/boost/boost_rose1.png"),
        "boost_rose3.png" => include_bytes!("../../resources/images/boost/boost_rose3.png"),
        "boost_spider0.png" => include_bytes!("../../resources/images/boost/boost_spider0.png"),
        "boost_spider1.png" => include_bytes!("../../resources/images/boost/boost_spider1.png"),
        "boost_spider3.png" => include_bytes!("../../resources/images/boost/boost_spider3.png"),
        "boost_strawberry0.png" => {
            include_bytes!("../../resources/images/boost/boost_strawberry0.png")
        }
        "boost_strawberry1.png" => {
            include_bytes!("../../resources/images/boost/boost_strawberry1.png")
        }
        "boost_strawberry3.png" => {
            include_bytes!("../../resources/images/boost/boost_strawberry3.png")
        }
        "boost_stump0.png" => include_bytes!("../../resources/images/boost/boost_stump0.png"),
        "boost_stump1.png" => include_bytes!("../../resources/images/boost/boost_stump1.png"),
        "boost_stump3.png" => include_bytes!("../../resources/images/boost/boost_stump3.png"),
        "boost_sunflower0.png" => {
            include_bytes!("../../resources/images/boost/boost_sunflower0.png")
        }
        "boost_sunflower1.png" => {
            include_bytes!("../../resources/images/boost/boost_sunflower1.png")
        }
        "boost_sunflower3.png" => {
            include_bytes!("../../resources/images/boost/boost_sunflower3.png")
        }
        "stickercub.png" => include_bytes!("../../resources/images/stickerstack/stickercub.png"),
        "stickerhive.png" => include_bytes!("../../resources/images/stickerstack/stickerhive.png"),
        "stickernormal.png" => {
            include_bytes!("../../resources/images/stickerstack/stickernormal.png")
        }
        "stickernormalalt.png" => {
            include_bytes!("../../resources/images/stickerstack/stickernormalalt.png")
        }
        "stickerstackdigit0.png" => {
            include_bytes!("../../resources/images/stickerstack/stickerstackdigit0.png")
        }
        "stickerstackdigit1.png" => {
            include_bytes!("../../resources/images/stickerstack/stickerstackdigit1.png")
        }
        "stickerstackdigit2.png" => {
            include_bytes!("../../resources/images/stickerstack/stickerstackdigit2.png")
        }
        "stickerstackdigit3.png" => {
            include_bytes!("../../resources/images/stickerstack/stickerstackdigit3.png")
        }
        "stickerstackdigit4.png" => {
            include_bytes!("../../resources/images/stickerstack/stickerstackdigit4.png")
        }
        "stickerstackdigit5.png" => {
            include_bytes!("../../resources/images/stickerstack/stickerstackdigit5.png")
        }
        "stickerstackdigit6.png" => {
            include_bytes!("../../resources/images/stickerstack/stickerstackdigit6.png")
        }
        "stickerstackdigit7.png" => {
            include_bytes!("../../resources/images/stickerstack/stickerstackdigit7.png")
        }
        "stickerstackdigit8.png" => {
            include_bytes!("../../resources/images/stickerstack/stickerstackdigit8.png")
        }
        "stickerstackdigit9.png" => {
            include_bytes!("../../resources/images/stickerstack/stickerstackdigit9.png")
        }
        "stickerstackdigit_close.png" => {
            include_bytes!("../../resources/images/stickerstack/stickerstackdigit_close.png")
        }
        "stickervoucher.png" => {
            include_bytes!("../../resources/images/stickerstack/stickervoucher.png")
        }
        "stickerprinterCD.png" => {
            include_bytes!("../../resources/images/stickerprinter/stickerprinterCD.png")
        }
        "stickerprinterConfirm.png" => {
            include_bytes!("../../resources/images/stickerprinter/stickerprinterConfirm.png")
        }
        "buffdigit0.png" => include_bytes!("../../resources/images/buffs/buffdigit0.png"),
        "buffdigit1.png" => include_bytes!("../../resources/images/buffs/buffdigit1.png"),
        "buffdigit2.png" => include_bytes!("../../resources/images/buffs/buffdigit2.png"),
        "buffdigit3.png" => include_bytes!("../../resources/images/buffs/buffdigit3.png"),
        "buffdigit4.png" => include_bytes!("../../resources/images/buffs/buffdigit4.png"),
        "buffdigit5.png" => include_bytes!("../../resources/images/buffs/buffdigit5.png"),
        "buffdigit6.png" => include_bytes!("../../resources/images/buffs/buffdigit6.png"),
        "buffdigit7.png" => include_bytes!("../../resources/images/buffs/buffdigit7.png"),
        "buffdigit8.png" => include_bytes!("../../resources/images/buffs/buffdigit8.png"),
        "buffdigit9.png" => include_bytes!("../../resources/images/buffs/buffdigit9.png"),
        "snowflake_identifier.png" => {
            include_bytes!("../../resources/images/buffs/snowflake_identifier.png")
        }
        "whirligig.png" => include_bytes!("../../resources/images/buffs/whirligig.png"),
        "science.png" => include_bytes!("../../resources/images/general/science.png"),
        "passcooldown.png" => include_bytes!("../../resources/images/collect/passcooldown.png"),
        "passfull.png" => include_bytes!("../../resources/images/collect/passfull.png"),
        "passnone.png" => include_bytes!("../../resources/images/collect/passnone.png"),
        "tunnelbearconfirm1.png" => {
            include_bytes!("../../resources/images/kill/tunnelbearconfirm1.png")
        }
        "tunnelbearconfirm2.png" => {
            include_bytes!("../../resources/images/kill/tunnelbearconfirm2.png")
        }
        "tunnelbearconfirm3.png" => {
            include_bytes!("../../resources/images/kill/tunnelbearconfirm3.png")
        }
        "vb_dead2.png" => include_bytes!("../../resources/images/kill/vb_dead2.png"),
        "vb_dead3.png" => include_bytes!("../../resources/images/kill/vb_dead3.png"),
        "vb_found2.png" => include_bytes!("../../resources/images/kill/vb_found2.png"),
        "vb_found3.png" => include_bytes!("../../resources/images/kill/vb_found3.png"),
        "confirm_night_grass.png" => {
            include_bytes!("../../resources/images/night/confirm_night_grass.png")
        }
        "day_ground.png" => include_bytes!("../../resources/images/night/day_ground.png"),
        "day_dande.png" => include_bytes!("../../resources/images/night/day_dande.png"),
        "day_stump.png" => include_bytes!("../../resources/images/night/day_stump.png"),
        "day_pa.png" => include_bytes!("../../resources/images/night/day_pa.png"),
        "day_clovb.png" => include_bytes!("../../resources/images/night/day_clovb.png"),
        "day_beesmas.png" => include_bytes!("../../resources/images/night/day_beesmas.png"),
        "day_ant.png" => include_bytes!("../../resources/images/night/day_ant.png"),
        "confirm_night_snow.png" => {
            include_bytes!("../../resources/images/night/confirm_night_snow.png")
        }
        "night_grass.png" => include_bytes!("../../resources/images/night/night_grass.png"),
        "night_snow.png" => include_bytes!("../../resources/images/night/night_snow.png"),
        "Chances1.png" => include_bytes!("../../resources/images/memorymatch/Chances1.png"),
        "Chances2.png" => include_bytes!("../../resources/images/memorymatch/Chances2.png"),
        "Chances3.png" => include_bytes!("../../resources/images/memorymatch/Chances3.png"),
        "Chances4.png" => include_bytes!("../../resources/images/memorymatch/Chances4.png"),
        "Chances5.png" => include_bytes!("../../resources/images/memorymatch/Chances5.png"),
        "Chances6.png" => include_bytes!("../../resources/images/memorymatch/Chances6.png"),
        "Chances7.png" => include_bytes!("../../resources/images/memorymatch/Chances7.png"),
        "Chances8.png" => include_bytes!("../../resources/images/memorymatch/Chances8.png"),
        "MMBlueExtract1.png" => {
            include_bytes!("../../resources/images/memorymatch/MMBlueExtract1.png")
        }
        "MMBlueExtract2.png" => {
            include_bytes!("../../resources/images/memorymatch/MMBlueExtract2.png")
        }
        "MMBlueberry1.png" => include_bytes!("../../resources/images/memorymatch/MMBlueberry1.png"),
        "MMBlueberry2.png" => include_bytes!("../../resources/images/memorymatch/MMBlueberry2.png"),
        "MMBorder.png" => include_bytes!("../../resources/images/memorymatch/MMBorder.png"),
        "MMCloudVial1.png" => include_bytes!("../../resources/images/memorymatch/MMCloudVial1.png"),
        "MMCloudVial2.png" => include_bytes!("../../resources/images/memorymatch/MMCloudVial2.png"),
        "MMCoconut1.png" => include_bytes!("../../resources/images/memorymatch/MMCoconut1.png"),
        "MMCoconut2.png" => include_bytes!("../../resources/images/memorymatch/MMCoconut2.png"),
        "MMCyanTrim1.png" => include_bytes!("../../resources/images/memorymatch/MMCyanTrim1.png"),
        "MMCyanTrim2.png" => include_bytes!("../../resources/images/memorymatch/MMCyanTrim2.png"),
        "MMDiamondEgg1.png" => {
            include_bytes!("../../resources/images/memorymatch/MMDiamondEgg1.png")
        }
        "MMDiamondEgg2.png" => {
            include_bytes!("../../resources/images/memorymatch/MMDiamondEgg2.png")
        }
        "MMEmptyTile.png" => include_bytes!("../../resources/images/memorymatch/MMEmptyTile.png"),
        "MMEnzyme1.png" => include_bytes!("../../resources/images/memorymatch/MMEnzyme1.png"),
        "MMEnzyme2.png" => include_bytes!("../../resources/images/memorymatch/MMEnzyme2.png"),
        "MMFieldDice1.png" => include_bytes!("../../resources/images/memorymatch/MMFieldDice1.png"),
        "MMFieldDice2.png" => include_bytes!("../../resources/images/memorymatch/MMFieldDice2.png"),
        "MMGingerbread1.png" => {
            include_bytes!("../../resources/images/memorymatch/MMGingerbread1.png")
        }
        "MMGingerbread2.png" => {
            include_bytes!("../../resources/images/memorymatch/MMGingerbread2.png")
        }
        "MMGlitter1.png" => include_bytes!("../../resources/images/memorymatch/MMGlitter1.png"),
        "MMGlitter2.png" => include_bytes!("../../resources/images/memorymatch/MMGlitter2.png"),
        "MMGlue1.png" => include_bytes!("../../resources/images/memorymatch/MMGlue1.png"),
        "MMGlue2.png" => include_bytes!("../../resources/images/memorymatch/MMGlue2.png"),
        "MMGoldEgg1.png" => include_bytes!("../../resources/images/memorymatch/MMGoldEgg1.png"),
        "MMGoldEgg2.png" => include_bytes!("../../resources/images/memorymatch/MMGoldEgg2.png"),
        "MMGumdrop1.png" => include_bytes!("../../resources/images/memorymatch/MMGumdrop1.png"),
        "MMGumdrop2.png" => include_bytes!("../../resources/images/memorymatch/MMGumdrop2.png"),
        "MMHardWax1.png" => include_bytes!("../../resources/images/memorymatch/MMHardWax1.png"),
        "MMHardWax2.png" => include_bytes!("../../resources/images/memorymatch/MMHardWax2.png"),
        "MMHoneysuckle1.png" => {
            include_bytes!("../../resources/images/memorymatch/MMHoneysuckle1.png")
        }
        "MMHoneysuckle2.png" => {
            include_bytes!("../../resources/images/memorymatch/MMHoneysuckle2.png")
        }
        "MMJellyBean1.png" => include_bytes!("../../resources/images/memorymatch/MMJellyBean1.png"),
        "MMJellyBean2.png" => include_bytes!("../../resources/images/memorymatch/MMJellyBean2.png"),
        "MMMagicBean1.png" => include_bytes!("../../resources/images/memorymatch/MMMagicBean1.png"),
        "MMMagicBean2.png" => include_bytes!("../../resources/images/memorymatch/MMMagicBean2.png"),
        "MMMicroConverter1.png" => {
            include_bytes!("../../resources/images/memorymatch/MMMicroConverter1.png")
        }
        "MMMicroConverter2.png" => {
            include_bytes!("../../resources/images/memorymatch/MMMicroConverter2.png")
        }
        "MMMoonCharm1.png" => include_bytes!("../../resources/images/memorymatch/MMMoonCharm1.png"),
        "MMMoonCharm2.png" => include_bytes!("../../resources/images/memorymatch/MMMoonCharm2.png"),
        "MMNeonberry1.png" => include_bytes!("../../resources/images/memorymatch/MMNeonberry1.png"),
        "MMNeonberry2.png" => include_bytes!("../../resources/images/memorymatch/MMNeonberry2.png"),
        "MMNightBell1.png" => include_bytes!("../../resources/images/memorymatch/MMNightBell1.png"),
        "MMNightBell2.png" => include_bytes!("../../resources/images/memorymatch/MMNightBell2.png"),
        "MMOil1.png" => include_bytes!("../../resources/images/memorymatch/MMOil1.png"),
        "MMOil2.png" => include_bytes!("../../resources/images/memorymatch/MMOil2.png"),
        "MMPineapple1.png" => include_bytes!("../../resources/images/memorymatch/MMPineapple1.png"),
        "MMPineapple2.png" => include_bytes!("../../resources/images/memorymatch/MMPineapple2.png"),
        "MMRedExtract1.png" => {
            include_bytes!("../../resources/images/memorymatch/MMRedExtract1.png")
        }
        "MMRedExtract2.png" => {
            include_bytes!("../../resources/images/memorymatch/MMRedExtract2.png")
        }
        "MMRoyalJelly1.png" => {
            include_bytes!("../../resources/images/memorymatch/MMRoyalJelly1.png")
        }
        "MMRoyalJelly2.png" => {
            include_bytes!("../../resources/images/memorymatch/MMRoyalJelly2.png")
        }
        "MMSilverEgg1.png" => include_bytes!("../../resources/images/memorymatch/MMSilverEgg1.png"),
        "MMSilverEgg2.png" => include_bytes!("../../resources/images/memorymatch/MMSilverEgg2.png"),
        "MMSmoothDice1.png" => {
            include_bytes!("../../resources/images/memorymatch/MMSmoothDice1.png")
        }
        "MMSmoothDice2.png" => {
            include_bytes!("../../resources/images/memorymatch/MMSmoothDice2.png")
        }
        "MMSoftWax1.png" => include_bytes!("../../resources/images/memorymatch/MMSoftWax1.png"),
        "MMSoftWax2.png" => include_bytes!("../../resources/images/memorymatch/MMSoftWax2.png"),
        "MMStarJelly1.png" => include_bytes!("../../resources/images/memorymatch/MMStarJelly1.png"),
        "MMStarJelly2.png" => include_bytes!("../../resources/images/memorymatch/MMStarJelly2.png"),
        "MMStinger1.png" => include_bytes!("../../resources/images/memorymatch/MMStinger1.png"),
        "MMStinger2.png" => include_bytes!("../../resources/images/memorymatch/MMStinger2.png"),
        "MMStrawberry1.png" => {
            include_bytes!("../../resources/images/memorymatch/MMStrawberry1.png")
        }
        "MMStrawberry2.png" => {
            include_bytes!("../../resources/images/memorymatch/MMStrawberry2.png")
        }
        "MMSunflowerSeed1.png" => {
            include_bytes!("../../resources/images/memorymatch/MMSunflowerSeed1.png")
        }
        "MMSunflowerSeed2.png" => {
            include_bytes!("../../resources/images/memorymatch/MMSunflowerSeed2.png")
        }
        "MMSuperSmoothie1.png" => {
            include_bytes!("../../resources/images/memorymatch/MMSuperSmoothie1.png")
        }
        "MMSuperSmoothie2.png" => {
            include_bytes!("../../resources/images/memorymatch/MMSuperSmoothie2.png")
        }
        "MMSwirledWax1.png" => {
            include_bytes!("../../resources/images/memorymatch/MMSwirledWax1.png")
        }
        "MMSwirledWax2.png" => {
            include_bytes!("../../resources/images/memorymatch/MMSwirledWax2.png")
        }
        "MMTicket1.png" => include_bytes!("../../resources/images/memorymatch/MMTicket1.png"),
        "MMTicket2.png" => include_bytes!("../../resources/images/memorymatch/MMTicket2.png"),
        "MMTitle.png" => include_bytes!("../../resources/images/memorymatch/MMTitle.png"),
        "MMTitleWide.png" => include_bytes!("../../resources/images/memorymatch/MMTitleWide.png"),
        "MMTreat1.png" => include_bytes!("../../resources/images/memorymatch/MMTreat1.png"),
        "MMTreat2.png" => include_bytes!("../../resources/images/memorymatch/MMTreat2.png"),
        "MMTropicalDrink1.png" => {
            include_bytes!("../../resources/images/memorymatch/MMTropicalDrink1.png")
        }
        "MMTropicalDrink2.png" => {
            include_bytes!("../../resources/images/memorymatch/MMTropicalDrink2.png")
        }
        "ChickDead.png" => include_bytes!("../../resources/images/ChickDead.png"),
        "ChickFled.png" => include_bytes!("../../resources/images/ChickFled.png"),
        "blove.png" => include_bytes!("../../resources/images/blove.png"),
        "crab.png" => include_bytes!("../../resources/images/crab.png"),
        "king.png" => include_bytes!("../../resources/images/king.png"),
        "kingfloor.png" => include_bytes!("../../resources/images/kingfloor.png"),
        "mondo3.png" => include_bytes!("../../resources/images/mondo3.png"),
        "mondobuff.png" => include_bytes!("../../resources/images/mondobuff.png"),
        "tunnelbear.png" => include_bytes!("../../resources/images/tunnelbear.png"),
        "tunnelbeardead.png" => include_bytes!("../../resources/images/tunnelbeardead.png"),
        "tokenlink.png" => include_bytes!("../../resources/images/general/tokenlink.png"),
        "keep.png" => include_bytes!("../../resources/images/general/keep.png"),
        "gumdrops.png" => include_bytes!("../../resources/images/inventory/gumdrops.png"),
        _ => return None,
    })
}

fn decode_template(name: &str) -> Result<Template> {
    let bytes = template_png(name).ok_or_else(|| anyhow!("unknown image template: {name}"))?;
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder
        .read_info()
        .with_context(|| format!("could not decode template {name}"))?;
    let mut buffer = vec![0_u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buffer)
        .with_context(|| format!("could not read template {name}"))?;
    let data = &buffer[..info.buffer_size()];
    let width = info.width as usize;
    let height = info.height as usize;
    let row_stride = info.line_size;
    let mut opaque = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let offset = y * row_stride
                + x * match info.color_type {
                    png::ColorType::Grayscale => 1,
                    png::ColorType::GrayscaleAlpha => 2,
                    png::ColorType::Rgb => 3,
                    png::ColorType::Rgba => 4,
                    png::ColorType::Indexed => {
                        return Err(anyhow!("template {name} was not expanded"));
                    }
                };
            let (rgb, alpha) = match info.color_type {
                png::ColorType::Grayscale => ([data[offset]; 3], 255),
                png::ColorType::GrayscaleAlpha => ([data[offset]; 3], data[offset + 1]),
                png::ColorType::Rgb => ([data[offset], data[offset + 1], data[offset + 2]], 255),
                png::ColorType::Rgba => (
                    [data[offset], data[offset + 1], data[offset + 2]],
                    data[offset + 3],
                ),
                png::ColorType::Indexed => unreachable!(),
            };
            if alpha > 0 {
                opaque.push((x, y, rgb));
            }
        }
    }
    Ok(Template {
        width,
        height,
        opaque,
    })
}

/// Natro `Gdip_ImageSearch` equivalent. Transparent template pixels are
/// ignored; opaque pixels must all be within `tolerance` per channel.
///
/// Search directions follow Natro's `Gdip_ImageSearch`:
/// 1 top->left->right, 2 bottom->left->right, 3 bottom->right->left,
/// 4 top->right->left, 5 left->top->bottom, 6 left->bottom->top,
/// 7 right->bottom->top and 8 right->top->bottom.
pub(crate) fn find_template_in_ppm(
    ppm: &Ppm,
    name: &str,
    region: SearchRegion,
    tolerance: u8,
    direction: u8,
) -> Result<Option<(usize, usize)>> {
    let template = decode_template(name)?;
    if template.opaque.is_empty() || template.width > ppm.width || template.height > ppm.height {
        return Ok(None);
    }
    let region_right = (region.x + region.width).min(ppm.width);
    let region_bottom = (region.y + region.height).min(ppm.height);
    if region_right < region.x + template.width || region_bottom < region.y + template.height {
        return Ok(None);
    }
    let max_x = region_right - template.width;
    let max_y = region_bottom - template.height;
    let matches_at = |x: usize, y: usize| -> bool {
        let (anchor_x, anchor_y, anchor) = template.opaque[0];
        let offset = ((y + anchor_y) * ppm.width + x + anchor_x) * 3;
        if ppm.pixels[offset].abs_diff(anchor[0]) > tolerance
            || ppm.pixels[offset + 1].abs_diff(anchor[1]) > tolerance
            || ppm.pixels[offset + 2].abs_diff(anchor[2]) > tolerance
        {
            return false;
        }
        for &(dx, dy, rgb) in &template.opaque[1..] {
            let offset = ((y + dy) * ppm.width + x + dx) * 3;
            if ppm.pixels[offset].abs_diff(rgb[0]) > tolerance
                || ppm.pixels[offset + 1].abs_diff(rgb[1]) > tolerance
                || ppm.pixels[offset + 2].abs_diff(rgb[2]) > tolerance
            {
                return false;
            }
        }
        true
    };

    let found = match direction {
        2 => (region.y..=max_y).rev().find_map(|y| {
            (region.x..=max_x)
                .find(|&x| matches_at(x, y))
                .map(|x| (x, y))
        }),
        3 => (region.y..=max_y).rev().find_map(|y| {
            (region.x..=max_x)
                .rev()
                .find(|&x| matches_at(x, y))
                .map(|x| (x, y))
        }),
        4 => (region.y..=max_y).find_map(|y| {
            (region.x..=max_x)
                .rev()
                .find(|&x| matches_at(x, y))
                .map(|x| (x, y))
        }),
        5 => (region.x..=max_x).find_map(|x| {
            (region.y..=max_y)
                .find(|&y| matches_at(x, y))
                .map(|y| (x, y))
        }),
        6 => (region.x..=max_x).find_map(|x| {
            (region.y..=max_y)
                .rev()
                .find(|&y| matches_at(x, y))
                .map(|y| (x, y))
        }),
        7 => (region.x..=max_x).rev().find_map(|x| {
            (region.y..=max_y)
                .rev()
                .find(|&y| matches_at(x, y))
                .map(|y| (x, y))
        }),
        8 => (region.x..=max_x).rev().find_map(|x| {
            (region.y..=max_y)
                .find(|&y| matches_at(x, y))
                .map(|y| (x, y))
        }),
        _ => (region.y..=max_y).find_map(|y| {
            (region.x..=max_x)
                .find(|&x| matches_at(x, y))
                .map(|x| (x, y))
        }),
    };
    Ok(found)
}

/// Natro `Gdip_ImageSearch(..., Instances := 0)` equivalent: return every
/// matching top-left position inside `region` in top->left->right order.
pub(crate) fn find_all_templates_in_ppm(
    ppm: &Ppm,
    name: &str,
    region: SearchRegion,
    tolerance: u8,
) -> Result<Vec<(usize, usize)>> {
    let template = decode_template(name)?;
    if template.opaque.is_empty() || template.width > ppm.width || template.height > ppm.height {
        return Ok(Vec::new());
    }
    let region_right = (region.x + region.width).min(ppm.width);
    let region_bottom = (region.y + region.height).min(ppm.height);
    if region_right < region.x + template.width || region_bottom < region.y + template.height {
        return Ok(Vec::new());
    }
    let max_x = region_right - template.width;
    let max_y = region_bottom - template.height;
    let mut found = Vec::new();
    for y in region.y..=max_y {
        for x in region.x..=max_x {
            let matched = template.opaque.iter().all(|&(dx, dy, rgb)| {
                let offset = ((y + dy) * ppm.width + x + dx) * 3;
                ppm.pixels[offset].abs_diff(rgb[0]) <= tolerance
                    && ppm.pixels[offset + 1].abs_diff(rgb[1]) <= tolerance
                    && ppm.pixels[offset + 2].abs_diff(rgb[2]) <= tolerance
            });
            if matched {
                found.push((x, y));
            }
        }
    }
    Ok(found)
}

fn nectar_percent_in_ppm(ppm: &Ppm<'_>, color: [u8; 3]) -> f64 {
    let right = 860.min(ppm.width);
    let bottom = 150.min(ppm.height);
    for y in 30.min(bottom)..bottom {
        for x in 0..right {
            let offset = (y * ppm.width + x) * 3;
            if ppm.pixels[offset] != color[0]
                || ppm.pixels[offset + 1] != color[1]
                || ppm.pixels[offset + 2] != color[2]
            {
                continue;
            }
            let mut pixels = 1_usize;
            let mut next_y = y + 1;
            while pixels <= 38 && next_y < ppm.height {
                let offset = (next_y * ppm.width + x) * 3;
                if ppm.pixels[offset] == color[0]
                    && ppm.pixels[offset + 1] == color[1]
                    && ppm.pixels[offset + 2] == color[2]
                {
                    pixels += 1;
                    next_y += 1;
                } else {
                    break;
                }
            }
            let mut percent = ((pixels as f64 / 38.0) * 100.0).round();
            if percent >= 100.0 {
                percent = 99.99;
            }
            return percent;
        }
    }
    0.0
}

/// Natro `ba_GetNectarPercent`: find the nectar's exact HUD color in the top
/// left and count the vertical fill run (38 pixels = 100%).
pub fn nectar_percent(display: &str, color: [u8; 3]) -> Result<f64> {
    let screenshot = capture_screen(display)?;
    let ppm = parse_ppm(&screenshot)?;
    Ok(nectar_percent_in_ppm(&ppm, color))
}

fn matches_color_at(ppm: &Ppm, x: usize, y: usize, color: [u8; 3]) -> bool {
    let offset = (y * ppm.width + x) * 3;
    ppm.pixels[offset] == color[0]
        && ppm.pixels[offset + 1] == color[1]
        && ppm.pixels[offset + 2] == color[2]
}

fn vertical_run(ppm: &Ppm, x: usize, y: usize, height: usize, color: [u8; 3]) -> bool {
    y + height <= ppm.height
        && x < ppm.width
        && (y..y + height).all(|row| matches_color_at(ppm, x, row, color))
}

fn planter_progress_in_ppm(ppm: &Ppm<'_>) -> Option<f64> {
    const PROGRESS: [u8; 3] = [0x86, 0xd5, 0x70];
    const REMAIN: [u8; 3] = [0x56, 0x78, 0x48];
    if ppm.width == 0 || ppm.height < 8 {
        return None;
    }
    let mut start = None;
    'start: for x in 0..ppm.width {
        for y in 0..=ppm.height - 8 {
            if vertical_run(ppm, x, y, 8, PROGRESS) {
                start = Some((x, y));
                break 'start;
            }
        }
    }
    let (start_x, start_y) = start?;
    let mut end_x = None;
    'end: for x in (start_x..ppm.width).rev() {
        for y in start_y..=(start_y + 1).min(ppm.height.saturating_sub(2)) {
            if vertical_run(ppm, x, y, 2, PROGRESS) {
                end_x = Some(x);
                break 'end;
            }
        }
    }
    let mut bar_end_x = None;
    'bar: for x in (start_x..ppm.width).rev() {
        for y in start_y..=(start_y + 1).min(ppm.height.saturating_sub(8)) {
            if vertical_run(ppm, x, y, 8, REMAIN) {
                bar_end_x = Some(x);
                break 'bar;
            }
        }
    }
    let (end_x, bar_end_x) = (end_x?, bar_end_x?);
    let denominator = bar_end_x + 1 - start_x;
    if denominator == 0 {
        return None;
    }
    Some((end_x + 1 - start_x) as f64 / denominator as f64)
}

/// Natro `nm_PlanterDetection`: find the green progress start/end and the
/// remaining dark-green bar and return the filled fraction.
pub fn planter_progress(display: &str) -> Result<Option<f64>> {
    let screenshot = capture_screen(display)?;
    let ppm = parse_ppm(&screenshot)?;
    Ok(planter_progress_in_ppm(&ppm))
}

#[cfg(test)]
mod tests {
    use super::{
        OCR_MARGIN, OCR_SCALE, Pollen, SearchRegion, decode_template, find_line_in_tsv,
        find_template_in_ppm, hive_prompt_visible_in_ppm, nectar_percent_in_ppm, parse_pollen,
        parse_ppm, planter_progress_in_ppm, prepare_pollen_ppm, red_cannon_template_pixel,
        red_cannon_visible_in_ppm,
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
    fn decodes_png_and_finds_template_with_transparency() {
        let template = decode_template("yes.png").unwrap();
        let (width, height) = (120, 60);
        let mut image = format!("P6\n{width} {height}\n255\n").into_bytes();
        let data_start = image.len();
        image.extend(std::iter::repeat_n(0_u8, width * height * 3));
        let origin_x = 33;
        let origin_y = 17;
        for &(dx, dy, rgb) in &template.opaque {
            let pixel = data_start + ((origin_y + dy) * width + origin_x + dx) * 3;
            image[pixel..pixel + 3].copy_from_slice(&rgb);
        }
        let ppm = parse_ppm(&image).unwrap();
        let region = SearchRegion::full(width, height);
        assert_eq!(
            find_template_in_ppm(&ppm, "yes.png", region, 0, 1).unwrap(),
            Some((origin_x, origin_y))
        );
        // A different opaque pixel color breaks an exact match...
        let (dx0, dy0, _) = template.opaque[0];
        let pixel = data_start + ((origin_y + dy0) * width + origin_x + dx0) * 3;
        image[pixel] = if image[pixel] > 128 {
            image[pixel] - 10
        } else {
            image[pixel] + 10
        };
        let changed = parse_ppm(&image).unwrap();
        assert_eq!(
            find_template_in_ppm(&changed, "yes.png", region, 0, 1).unwrap(),
            None
        );
        // ...but tolerance 10 still accepts it.
        assert_eq!(
            find_template_in_ppm(&changed, "yes.png", region, 10, 1).unwrap(),
            Some((origin_x, origin_y))
        );
    }

    #[test]
    fn searches_all_eight_image_search_directions() {
        let template = decode_template("yes.png").unwrap();
        let (width, height) = (160, 90);
        let mut image = format!("P6\n{width} {height}\n255\n").into_bytes();
        let data_start = image.len();
        image.extend(std::iter::repeat_n(0_u8, width * height * 3));
        for (origin_x, origin_y) in [(5, 5), (120, 5), (5, 60), (120, 60)] {
            for &(dx, dy, rgb) in &template.opaque {
                let pixel = data_start + ((origin_y + dy) * width + origin_x + dx) * 3;
                image[pixel..pixel + 3].copy_from_slice(&rgb);
            }
        }
        let ppm = parse_ppm(&image).unwrap();
        let region = SearchRegion::full(width, height);
        let expected = [
            (1, (5, 5)),
            (2, (5, 60)),
            (3, (120, 60)),
            (4, (120, 5)),
            (5, (5, 5)),
            (6, (5, 60)),
            (7, (120, 60)),
            (8, (120, 5)),
        ];
        for (direction, position) in expected {
            assert_eq!(
                find_template_in_ppm(&ppm, "yes.png", region, 0, direction).unwrap(),
                Some(position),
                "direction {direction}"
            );
        }
    }

    #[test]
    fn registers_collect_templates() {
        for name in [
            "CancelCraft.png",
            "EndCraftG.png",
            "EndCraftR.png",
            "NoItems.png",
            "dialog.png",
        ] {
            assert!(decode_template(name).is_ok(), "{name}");
        }
        for name in [
            "Chances1.png",
            "Chances2.png",
            "Chances3.png",
            "Chances4.png",
            "Chances5.png",
            "Chances6.png",
            "Chances7.png",
            "Chances8.png",
            "ChickDead.png",
            "ChickFled.png",
            "MMBlueExtract1.png",
            "MMBlueExtract2.png",
            "MMBlueberry1.png",
            "MMBlueberry2.png",
            "MMBorder.png",
            "MMCloudVial1.png",
            "MMCloudVial2.png",
            "MMCoconut1.png",
            "MMCoconut2.png",
            "MMCyanTrim1.png",
            "MMCyanTrim2.png",
            "MMDiamondEgg1.png",
            "MMDiamondEgg2.png",
            "MMEmptyTile.png",
            "MMEnzyme1.png",
            "MMEnzyme2.png",
            "MMFieldDice1.png",
            "MMFieldDice2.png",
            "MMGingerbread1.png",
            "MMGingerbread2.png",
            "MMGlitter1.png",
            "MMGlitter2.png",
            "MMGlue1.png",
            "MMGlue2.png",
            "MMGoldEgg1.png",
            "MMGoldEgg2.png",
            "MMGumdrop1.png",
            "MMGumdrop2.png",
            "MMHardWax1.png",
            "MMHardWax2.png",
            "MMHoneysuckle1.png",
            "MMHoneysuckle2.png",
            "MMJellyBean1.png",
            "MMJellyBean2.png",
            "MMMagicBean1.png",
            "MMMagicBean2.png",
            "MMMicroConverter1.png",
            "MMMicroConverter2.png",
            "MMMoonCharm1.png",
            "MMMoonCharm2.png",
            "MMNeonberry1.png",
            "MMNeonberry2.png",
            "MMNightBell1.png",
            "MMNightBell2.png",
            "MMOil1.png",
            "MMOil2.png",
            "MMPineapple1.png",
            "MMPineapple2.png",
            "MMRedExtract1.png",
            "MMRedExtract2.png",
            "MMRoyalJelly1.png",
            "MMRoyalJelly2.png",
            "MMSilverEgg1.png",
            "MMSilverEgg2.png",
            "MMSmoothDice1.png",
            "MMSmoothDice2.png",
            "MMSoftWax1.png",
            "MMSoftWax2.png",
            "MMStarJelly1.png",
            "MMStarJelly2.png",
            "MMStinger1.png",
            "MMStinger2.png",
            "MMStrawberry1.png",
            "MMStrawberry2.png",
            "MMSunflowerSeed1.png",
            "MMSunflowerSeed2.png",
            "MMSuperSmoothie1.png",
            "MMSuperSmoothie2.png",
            "MMSwirledWax1.png",
            "MMSwirledWax2.png",
            "MMTicket1.png",
            "MMTicket2.png",
            "MMTitle.png",
            "MMTitleWide.png",
            "MMTreat1.png",
            "MMTreat2.png",
            "MMTropicalDrink1.png",
            "MMTropicalDrink2.png",
            "blove.png",
            "confirm_night_grass.png",
            "confirm_night_snow.png",
            "crab.png",
            "gumdrops.png",
            "keep.png",
            "king.png",
            "kingfloor.png",
            "mondo3.png",
            "mondobuff.png",
            "day_ground.png",
            "day_dande.png",
            "day_stump.png",
            "day_pa.png",
            "day_clovb.png",
            "day_beesmas.png",
            "day_ant.png",
            "night_grass.png",
            "night_snow.png",
            "passcooldown.png",
            "passfull.png",
            "passnone.png",
            "tokenlink.png",
            "tunnelbear.png",
            "tunnelbearconfirm1.png",
            "tunnelbearconfirm2.png",
            "tunnelbearconfirm3.png",
            "tunnelbeardead.png",
            "vb_dead2.png",
            "vb_dead3.png",
            "vb_found2.png",
            "vb_found3.png",
        ] {
            assert!(decode_template(name).is_ok(), "{name}");
        }
        for item in crate::core::blender_shrine::BlenderItem::ALL {
            assert!(
                decode_template(&item.image_name()).is_ok(),
                "{}",
                item.as_str()
            );
        }
        for item in crate::core::blender_shrine::ShrineItem::ALL {
            assert!(
                decode_template(item.image_name()).is_ok(),
                "{}",
                item.as_str()
            );
        }
    }

    #[test]
    fn finds_ocr_text_line_in_tsv() {
        let tsv = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n5\t1\t1\t1\t2\t1\t143\t562\t59\t15\t92\tPlastic\n5\t1\t1\t1\t2\t2\t210\t562\t63\t15\t92\tPlanter\n5\t1\t1\t1\t3\t1\t145\t600\t50\t15\t90\tOther\n";
        assert_eq!(find_line_in_tsv(tsv, "Plastic Planter"), Some((143, 562)));
        assert_eq!(find_line_in_tsv(tsv, "Heat-Treated Planter"), None);
    }

    #[test]
    fn finds_template_with_transparent_top_left() {
        let template = decode_template("itemmenu.png").unwrap();
        let width = template.width + 40;
        let height = template.height + 40;
        let mut image = format!("P6\n{width} {height}\n255\n").into_bytes();
        let data_start = image.len();
        image.extend(std::iter::repeat_n(0_u8, width * height * 3));
        for &(dx, dy, rgb) in &template.opaque {
            let offset = data_start + ((20 + dy) * width + 10 + dx) * 3;
            image[offset..offset + 3].copy_from_slice(&rgb);
        }
        let ppm = parse_ppm(&image).unwrap();
        assert_eq!(
            find_template_in_ppm(
                &ppm,
                "itemmenu.png",
                SearchRegion::full(width, height),
                0,
                1
            )
            .unwrap(),
            Some((10, 20))
        );
    }

    #[test]
    fn detects_nectar_fill_and_planter_progress() {
        let width = 300;
        let height = 100;
        let mut image = format!("P6\n{width} {height}\n255\n").into_bytes();
        let data_start = image.len();
        image.extend(std::iter::repeat_n(0_u8, width * height * 3));
        let nectar = [0x7e, 0x9e, 0xb3];
        // 19 pixels down = round(19/38*100) = 50%.
        for y in 40..59 {
            let pixel = data_start + (y * width + 100) * 3;
            image[pixel..pixel + 3].copy_from_slice(&nectar);
        }
        let ppm = parse_ppm(&image).unwrap();
        assert_eq!(nectar_percent_in_ppm(&ppm, nectar), 50.0);
        assert_eq!(nectar_percent_in_ppm(&ppm, [1, 2, 3]), 0.0);
        // Full 38-pixel run is clamped to Natro's 99.99.
        for y in 40..78 {
            let pixel = data_start + (y * width + 100) * 3;
            image[pixel..pixel + 3].copy_from_slice(&nectar);
        }
        let ppm = parse_ppm(&image).unwrap();
        assert_eq!(nectar_percent_in_ppm(&ppm, nectar), 99.99);

        // Progress bar 10..=29 green, 30..=49 remain -> 20/40 = 0.5.
        let progress = [0x86, 0xd5, 0x70];
        let remain = [0x56, 0x78, 0x48];
        for x in 10..50 {
            let color = if x < 30 { progress } else { remain };
            for y in 50..58 {
                let pixel = data_start + (y * width + x) * 3;
                image[pixel..pixel + 3].copy_from_slice(&color);
            }
        }
        let ppm = parse_ppm(&image).unwrap();
        assert_eq!(planter_progress_in_ppm(&ppm), Some(0.5));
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
