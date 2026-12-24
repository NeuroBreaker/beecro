use anyhow::{Result, anyhow};
use std::{env, fs, os::unix::fs::MetadataExt};

pub fn runtime_dir() -> Result<String> {
    if let Ok(val) = env::var("XDG_RUNTIME_DIR") {
        return Ok(val);
    }
    Err(anyhow!("XDG_RUNTIME_DIR not found"))
}

pub fn uid() -> Result<u32> {
    Ok(fs::metadata("/proc/self")?.uid())
}
