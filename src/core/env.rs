use std::{env, fs, os::unix::fs::MetadataExt, path::PathBuf};
use anyhow::{Result, anyhow};

pub fn home_dir() -> Result<String> {
    if let Ok(val) = env::var("HOME") {
        return Ok(val)
    }
    Err(anyhow!("HOME directory not found"))
}

pub fn runtime_dir() -> Result<String> {
    if let Ok(val) = env::var("XDG_RUNTIME_DIR") {
        return Ok(val);
    }
    Err(anyhow!("XDG_RUNTIME_DIR not found"))
}

pub fn uid() -> Result<u32> {
    Ok(fs::metadata("/proc/self")?.uid())
}
