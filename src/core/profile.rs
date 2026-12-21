use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::env::home_dir;

use anyhow::Result;

pub fn flags() {}

pub fn prepare_profile(id: u32) -> Result<PathBuf> {
    let profile = Path::new(&home_dir()?).join(format!("mocktail-profiles/profile-{id}"));

    for sub_dir in [
        "config/mocktail",
        "data/mocktail",
        "state/mocktail",
        "cache/mocktail"
    ] {
        fs::create_dir_all(profile.join(sub_dir))?
    }

    Ok(profile)
}
