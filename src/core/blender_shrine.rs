//! Natro Macro Blender and Wind Shrine settings, timer state and persistence.
//!
//! Mirrors the Blender/Shrine sections of `submacros/PlanterTimers.ahk` and
//! `nm_Blender`, `nm_BlenderRotation`, `nm_shrine`, `nm_ShrineRotation` in
//! `submacros/natro_macro.ahk`. Runtime input/screen work lives in
//! `collect_actions.rs`; this module stays pure so timers, rotation and
//! persistence can be unit-tested.

use std::{fs, os::unix::fs::DirBuilderExt, path::PathBuf};

use anyhow::{Context, Result, anyhow};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlenderItem {
    RedExtract,
    BlueExtract,
    Enzymes,
    Oil,
    Glue,
    TropicalDrink,
    Gumdrops,
    MoonCharms,
    Glitter,
    StarJelly,
    PurplePotion,
    SoftWax,
    HardWax,
    SwirledWax,
    CausticWax,
    FieldDice,
    SmoothDice,
    LoadedDice,
    SuperSmoothie,
    Turpentine,
}

impl BlenderItem {
    /// Natro `ba_AddBlenderItemButton` dialog order (SuperSmoothie is not in
    /// the add dialog, but old configs can still contain it).
    pub const ADD_DIALOG: [Self; 19] = [
        Self::RedExtract,
        Self::BlueExtract,
        Self::Enzymes,
        Self::Oil,
        Self::Glue,
        Self::TropicalDrink,
        Self::Gumdrops,
        Self::MoonCharms,
        Self::Glitter,
        Self::StarJelly,
        Self::PurplePotion,
        Self::SoftWax,
        Self::HardWax,
        Self::SwirledWax,
        Self::CausticWax,
        Self::FieldDice,
        Self::SmoothDice,
        Self::LoadedDice,
        Self::Turpentine,
    ];

    /// Natro main GUI `ba_AddBlenderItemButton` order.
    pub const ALL: [Self; 20] = [
        Self::RedExtract,
        Self::BlueExtract,
        Self::Enzymes,
        Self::Oil,
        Self::Glue,
        Self::TropicalDrink,
        Self::Gumdrops,
        Self::MoonCharms,
        Self::Glitter,
        Self::StarJelly,
        Self::PurplePotion,
        Self::SoftWax,
        Self::HardWax,
        Self::SwirledWax,
        Self::CausticWax,
        Self::FieldDice,
        Self::SmoothDice,
        Self::LoadedDice,
        Self::SuperSmoothie,
        Self::Turpentine,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::RedExtract => "RedExtract",
            Self::BlueExtract => "BlueExtract",
            Self::Enzymes => "Enzymes",
            Self::Oil => "Oil",
            Self::Glue => "Glue",
            Self::TropicalDrink => "TropicalDrink",
            Self::Gumdrops => "Gumdrops",
            Self::MoonCharms => "MoonCharms",
            Self::Glitter => "Glitter",
            Self::StarJelly => "StarJelly",
            Self::PurplePotion => "PurplePotion",
            Self::SoftWax => "SoftWax",
            Self::HardWax => "HardWax",
            Self::SwirledWax => "SwirledWax",
            Self::CausticWax => "CausticWax",
            Self::FieldDice => "FieldDice",
            Self::SmoothDice => "SmoothDice",
            Self::LoadedDice => "LoadedDice",
            Self::SuperSmoothie => "SuperSmoothie",
            Self::Turpentine => "Turpentine",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::RedExtract => "Red Extract",
            Self::BlueExtract => "Blue Extract",
            Self::TropicalDrink => "Tropical Drink",
            Self::MoonCharms => "Moon Charms",
            Self::PurplePotion => "Purple Potion",
            Self::StarJelly => "Star Jelly",
            Self::SoftWax => "Soft Wax",
            Self::HardWax => "Hard Wax",
            Self::SwirledWax => "Swirled Wax",
            Self::CausticWax => "Caustic Wax",
            Self::FieldDice => "Field Dice",
            Self::SmoothDice => "Smooth Dice",
            Self::LoadedDice => "Loaded Dice",
            Self::SuperSmoothie => "Super Smoothie",
            _ => self.as_str(),
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|item| item.as_str().eq_ignore_ascii_case(value))
    }

    pub fn image_name(self) -> String {
        format!("{}B.png", self.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShrineItem {
    RedExtract,
    BlueExtract,
    BlueBerry,
    Pineapple,
    StrawBerry,
    Sunflower,
    Enzymes,
    Oil,
    Glue,
    TropicalDrink,
    Gumdrops,
    MoonCharms,
    Glitter,
    StarJelly,
    PurplePotion,
    AntPass,
    CloudVial,
    SoftWax,
    HardWax,
    SwirledWax,
    CausticWax,
    FieldDice,
    SmoothDice,
    LoadedDice,
    Turpentine,
}

impl ShrineItem {
    /// Natro `ba_AddShrineItemButton` order.
    pub const ALL: [Self; 25] = [
        Self::RedExtract,
        Self::BlueExtract,
        Self::BlueBerry,
        Self::Pineapple,
        Self::StrawBerry,
        Self::Sunflower,
        Self::Enzymes,
        Self::Oil,
        Self::Glue,
        Self::TropicalDrink,
        Self::Gumdrops,
        Self::MoonCharms,
        Self::Glitter,
        Self::StarJelly,
        Self::PurplePotion,
        Self::AntPass,
        Self::CloudVial,
        Self::SoftWax,
        Self::HardWax,
        Self::SwirledWax,
        Self::CausticWax,
        Self::FieldDice,
        Self::SmoothDice,
        Self::LoadedDice,
        Self::Turpentine,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::RedExtract => "RedExtract",
            Self::BlueExtract => "BlueExtract",
            Self::BlueBerry => "BlueBerry",
            Self::Pineapple => "Pineapple",
            Self::StrawBerry => "StrawBerry",
            Self::Sunflower => "Sunflower",
            Self::Enzymes => "Enzymes",
            Self::Oil => "Oil",
            Self::Glue => "Glue",
            Self::TropicalDrink => "TropicalDrink",
            Self::Gumdrops => "Gumdrops",
            Self::MoonCharms => "MoonCharms",
            Self::Glitter => "Glitter",
            Self::StarJelly => "StarJelly",
            Self::PurplePotion => "PurplePotion",
            Self::AntPass => "AntPass",
            Self::CloudVial => "CloudVial",
            Self::SoftWax => "SoftWax",
            Self::HardWax => "HardWax",
            Self::SwirledWax => "SwirledWax",
            Self::CausticWax => "CausticWax",
            Self::FieldDice => "FieldDice",
            Self::SmoothDice => "SmoothDice",
            Self::LoadedDice => "LoadedDice",
            Self::Turpentine => "Turpentine",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::RedExtract => "Red Extract",
            Self::BlueExtract => "Blue Extract",
            Self::BlueBerry => "Blueberry",
            Self::StrawBerry => "Strawberry",
            Self::TropicalDrink => "Tropical Drink",
            Self::MoonCharms => "Moon Charms",
            Self::StarJelly => "Star Jelly",
            Self::PurplePotion => "Purple Potion",
            Self::AntPass => "Ant Pass",
            Self::CloudVial => "Cloud Vial",
            Self::SoftWax => "Soft Wax",
            Self::HardWax => "Hard Wax",
            Self::SwirledWax => "Swirled Wax",
            Self::CausticWax => "Caustic Wax",
            Self::FieldDice => "Field Dice",
            Self::SmoothDice => "Smooth Dice",
            Self::LoadedDice => "Loaded Dice",
            _ => self.as_str(),
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|item| item.as_str().eq_ignore_ascii_case(value))
    }

    pub fn image_name(self) -> &'static str {
        match self {
            Self::BlueBerry => "Blueberry.png",
            Self::StrawBerry => "Strawberry.png",
            Self::StarJelly => "Starjelly.png",
            Self::RedExtract => "RedExtract.png",
            Self::BlueExtract => "BlueExtract.png",
            Self::Pineapple => "Pineapple.png",
            Self::Sunflower => "Sunflower.png",
            Self::Enzymes => "Enzymes.png",
            Self::Oil => "Oil.png",
            Self::Glue => "Glue.png",
            Self::TropicalDrink => "TropicalDrink.png",
            Self::Gumdrops => "Gumdrops.png",
            Self::MoonCharms => "MoonCharms.png",
            Self::Glitter => "Glitter.png",
            Self::PurplePotion => "PurplePotion.png",
            Self::AntPass => "AntPass.png",
            Self::CloudVial => "CloudVial.png",
            Self::SoftWax => "SoftWax.png",
            Self::HardWax => "HardWax.png",
            Self::SwirledWax => "SwirledWax.png",
            Self::CausticWax => "CausticWax.png",
            Self::FieldDice => "FieldDice.png",
            Self::SmoothDice => "SmoothDice.png",
            Self::LoadedDice => "LoadedDice.png",
            Self::Turpentine => "Turpentine.png",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepeatLimit {
    Count(u32),
    Infinite,
}

impl Default for RepeatLimit {
    fn default() -> Self {
        Self::Count(1)
    }
}

impl RepeatLimit {
    pub fn is_active(self) -> bool {
        match self {
            Self::Infinite => true,
            Self::Count(remaining) => remaining > 0,
        }
    }

    pub fn decrement(&mut self) {
        if let Self::Count(remaining) = self {
            *self = Self::Count(remaining.saturating_sub(1));
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        if raw.eq_ignore_ascii_case("infinite") || raw == "∞" {
            return Some(Self::Infinite);
        }
        raw.parse::<u32>()
            .ok()
            .map(|value| Self::Count(value.min(999)))
    }

    fn encode(self) -> String {
        match self {
            Self::Infinite => "Infinite".to_owned(),
            Self::Count(value) => value.to_string(),
        }
    }

    fn label(self) -> String {
        match self {
            Self::Infinite => "∞".to_owned(),
            Self::Count(value) => value.to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlenderSlot {
    pub item: Option<BlenderItem>,
    pub amount: u32,
    pub index: RepeatLimit,
    pub time: i64,
    pub count: u32,
}

impl Default for BlenderSlot {
    fn default() -> Self {
        Self {
            item: None,
            amount: 0,
            index: RepeatLimit::Count(1),
            time: 0,
            count: 0,
        }
    }
}

impl BlenderSlot {
    fn is_active(&self) -> bool {
        self.item.is_some() && self.index.is_active()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShrineSlot {
    pub item: Option<ShrineItem>,
    pub amount: u32,
    pub index: RepeatLimit,
}

impl Default for ShrineSlot {
    fn default() -> Self {
        Self {
            item: None,
            amount: 0,
            index: RepeatLimit::Count(1),
        }
    }
}

impl ShrineSlot {
    fn is_active(&self) -> bool {
        self.item.is_some() && self.index.is_active()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlenderShrineState {
    pub blender: [BlenderSlot; 3],
    /// 0-based current Blender slot (`BlenderRot` in Natro).
    pub blender_rot: usize,
    pub last_blender_rot: usize,
    pub blender_end: bool,
    pub blender_check: bool,
    pub timer_interval: i64,
    pub shrine: [ShrineSlot; 2],
    /// 0-based current Wind Shrine slot (`ShrineRot` in Natro).
    pub shrine_rot: usize,
    pub shrine_check: bool,
    pub last_shrine: i64,
}

impl Default for BlenderShrineState {
    fn default() -> Self {
        Self {
            blender: Default::default(),
            blender_rot: 0,
            last_blender_rot: 0,
            blender_end: false,
            blender_check: true,
            timer_interval: 0,
            shrine: Default::default(),
            shrine_rot: 0,
            shrine_check: false,
            last_shrine: 1,
        }
    }
}

pub fn timer_duration(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let secs = seconds % 60;
    if seconds >= 3600 {
        format!("{hours}h {minutes}m {secs}s")
    } else if seconds >= 60 {
        format!("{minutes}m {secs}s")
    } else {
        format!("{secs}s")
    }
}

fn ceil_div(value: i64, divisor: i64) -> i64 {
    -((-value).div_euclid(divisor))
}

impl BlenderShrineState {
    pub fn blender_time_label(&self, slot: usize, now: i64) -> String {
        let Some(slot) = self.blender.get(slot) else {
            return "No Item".to_owned();
        };
        if slot.item.is_none() {
            return "No Item".to_owned();
        }
        let remaining = slot.time - now;
        if remaining > 0 {
            timer_duration(remaining)
        } else {
            "Ready".to_owned()
        }
    }

    pub fn shrine_time_label(&self, slot: usize, now: i64) -> String {
        let Some(slot_data) = self.shrine.get(slot) else {
            return "No Item".to_owned();
        };
        if slot_data.item.is_none() {
            return "No Item".to_owned();
        }
        let target = self.last_shrine.saturating_add(3600 * (slot as i64 + 1));
        let remaining = target - now;
        if remaining > 0 {
            timer_duration(remaining)
        } else {
            "Ready".to_owned()
        }
    }

    pub fn blender_amount_label(&self, slot: usize) -> String {
        let Some(slot) = self.blender.get(slot) else {
            return String::new();
        };
        format!("({}/{}) [{}]", slot.count, slot.amount, slot.index.label())
    }

    pub fn shrine_amount_label(&self, slot: usize) -> String {
        let Some(slot) = self.shrine.get(slot) else {
            return String::new();
        };
        format!("({}) [{}]", slot.amount, slot.index.label())
    }

    /// Natro timer panel's `BlenderCount` recalculation.
    pub fn update_blender_count(&mut self, now: i64) -> bool {
        let slot_index = self.last_blender_rot.min(2);
        let old = self.blender[slot_index].count;
        let slot = &mut self.blender[slot_index];
        if slot.item.is_some() {
            let test = slot.amount as i64 - ceil_div(slot.time - now, 300);
            if test >= 0 && test <= slot.amount as i64 {
                slot.count = test as u32;
            }
        }
        let is_current = slot_index == self.blender_rot;
        if slot.item.is_none() || is_current {
            slot.count = 0;
        }
        self.blender[slot_index].count != old
    }

    /// Natro `nm_BlenderRotation`.
    pub fn rotate_blender(&mut self) -> bool {
        let old_rot = self.blender_rot;
        let old_check = self.blender_check;
        for iteration in 1..=4 {
            if self.blender[self.blender_rot].is_active() {
                self.blender_check = true;
                break;
            }
            self.blender_rot = (self.blender_rot + 1) % 3;
            if iteration == 4 {
                self.blender_check = false;
                break;
            }
        }
        self.blender_rot != old_rot || self.blender_check != old_check
    }

    /// Natro `nm_ShrineRotation`.
    pub fn rotate_shrine(&mut self) -> bool {
        let old_rot = self.shrine_rot;
        let old_check = self.shrine_check;
        for iteration in 1..=3 {
            if self.shrine[self.shrine_rot].is_active() {
                self.shrine_check = true;
                break;
            }
            self.shrine_rot = (self.shrine_rot + 1) % 2;
            if iteration == 3 {
                self.shrine_check = false;
                break;
            }
        }
        self.shrine_rot != old_rot || self.shrine_check != old_check
    }

    pub fn blender_due(&self, now: i64) -> bool {
        let slot = self.last_blender_rot.min(2);
        if !self.blender_check {
            return false;
        }
        let time_for = self.blender[slot].time.saturating_sub(self.timer_interval);
        now.saturating_sub(time_for) > self.timer_interval
    }

    pub fn shrine_due(&self, now: i64) -> bool {
        self.shrine_check && now.saturating_sub(self.last_shrine) > 3600
    }

    pub fn blender_ready(&mut self, slot: usize) -> bool {
        let Some(entry) = self.blender.get_mut(slot) else {
            return false;
        };
        if entry.item.is_none() {
            return false;
        }
        entry.count = 0;
        entry.time = 0;
        self.blender_rot = slot;
        self.blender_end = true;
        true
    }

    pub fn blender_clear(&mut self, slot: usize) -> bool {
        let Some(entry) = self.blender.get_mut(slot) else {
            return false;
        };
        if entry.item.is_none() {
            return false;
        }
        *entry = BlenderSlot::default();
        self.blender_rot = slot;
        true
    }

    pub fn blender_adjust_amount(&mut self, slot: usize, delta: i32) -> bool {
        let Some(entry) = self.blender.get_mut(slot) else {
            return false;
        };
        if entry.item.is_none() {
            return false;
        }
        if delta < 0 {
            if entry.amount > 1 {
                entry.amount -= 1;
            }
        } else if delta > 0 {
            entry.amount = entry.amount.saturating_add(1);
        }
        if self.last_blender_rot == slot {
            self.timer_interval = entry.amount as i64 * 300;
        }
        true
    }

    pub fn shrine_ready(&mut self, slot: usize) -> bool {
        let Some(entry) = self.shrine.get(slot) else {
            return false;
        };
        if entry.item.is_none() {
            return false;
        }
        self.last_shrine = 0;
        self.shrine_rot = slot;
        true
    }

    pub fn shrine_clear(&mut self, slot: usize) -> bool {
        let Some(entry) = self.shrine.get_mut(slot) else {
            return false;
        };
        if entry.item.is_none() {
            return false;
        }
        *entry = ShrineSlot::default();
        self.last_shrine = 0;
        true
    }

    pub fn shrine_adjust_amount(&mut self, slot: usize, delta: i32) -> bool {
        let Some(entry) = self.shrine.get_mut(slot) else {
            return false;
        };
        if entry.item.is_none() {
            return false;
        }
        if delta < 0 {
            if entry.amount > 1 {
                entry.amount -= 1;
            }
        } else if delta > 0 {
            entry.amount = entry.amount.saturating_add(1);
        }
        true
    }

    pub fn add_blender_slot(
        &mut self,
        slot: usize,
        item: BlenderItem,
        amount: u32,
        index: RepeatLimit,
    ) -> bool {
        let Some(entry) = self.blender.get_mut(slot) else {
            return false;
        };
        entry.item = Some(item);
        entry.amount = amount.clamp(1, 999);
        entry.index = match index {
            RepeatLimit::Infinite => RepeatLimit::Infinite,
            RepeatLimit::Count(value) => RepeatLimit::Count(value.clamp(1, 999)),
        };
        true
    }

    pub fn add_shrine_slot(
        &mut self,
        slot: usize,
        item: ShrineItem,
        amount: u32,
        index: RepeatLimit,
    ) -> bool {
        let Some(entry) = self.shrine.get_mut(slot) else {
            return false;
        };
        entry.item = Some(item);
        entry.amount = amount.clamp(1, 999);
        entry.index = match index {
            RepeatLimit::Infinite => RepeatLimit::Infinite,
            RepeatLimit::Count(value) => RepeatLimit::Count(value.clamp(1, 999)),
        };
        true
    }

    /// Predict timers for the current Blender slot and the following active
    /// slots, as Natro does after a collection or a failed second attempt.
    pub fn predict_blender_times(&mut self, now: i64) {
        let first = self.blender_rot.min(2);
        let first_duration = self.blender[first].amount as i64 * 300;
        self.blender[first].time = first_duration.saturating_add(now);
        let mut accumulated = first_duration;
        let mut slot = first;
        loop {
            slot = (slot + 1) % 3;
            if slot == first {
                break;
            }
            if !self.blender[slot].is_active() {
                continue;
            }
            accumulated = accumulated.saturating_add(self.blender[slot].amount as i64 * 300);
            self.blender[slot].time = accumulated.saturating_add(now);
        }
    }

    /// Successful Blender collection, mirroring the state writes at the end
    /// of Natro's `nm_Blender` item-found branch.
    pub fn blender_collection_success(&mut self, now: i64) {
        let current = self.blender_rot.min(2);
        let last = self.last_blender_rot.min(2);
        self.blender[last].count = 0;
        self.predict_blender_times(now);
        self.timer_interval = self.blender[current].amount as i64 * 300;
        self.last_blender_rot = current;
        self.blender_rot = (current + 1) % 3;
        self.rotate_blender();
        let next = self.blender_rot.min(2);
        self.blender[next].index.decrement();
    }

    /// Blender item not in stock: clear the slot and rotate. Returns whether
    /// Natro's `BlenderCheck` is still set (the outer attempt loop continues).
    pub fn blender_collection_no_items(&mut self) -> bool {
        let current = self.blender_rot.min(2);
        self.blender[current] = BlenderSlot::default();
        self.rotate_blender();
        self.blender_check
    }

    /// Second Blender attempt failed to find the item: predict times for the
    /// current rotation without advancing it.
    pub fn blender_collection_failed(&mut self, now: i64) {
        self.predict_blender_times(now);
    }

    /// Successful Wind Shrine donation: decrement the current slot's repeat
    /// count, then advance and rotate to the next slot.
    pub fn shrine_collection_success(&mut self) {
        let current = self.shrine_rot.min(1);
        self.shrine[current].index.decrement();
        self.shrine_rot = (current + 1) % 2;
        self.rotate_shrine();
    }

    pub fn encode(&self) -> String {
        let flag = |value: bool| if value { "1" } else { "0" };
        let mut lines = vec![
            "v1".to_owned(),
            format!("blender_rot={}", self.blender_rot + 1),
            format!("last_blender_rot={}", self.last_blender_rot + 1),
            format!("blender_end={}", flag(self.blender_end)),
            format!("blender_check={}", flag(self.blender_check)),
            format!("timer_interval={}", self.timer_interval),
        ];
        for (index, slot) in self.blender.iter().enumerate() {
            lines.push(format!(
                "blender{}={}|{}|{}|{}|{}",
                index + 1,
                slot.item.map(BlenderItem::as_str).unwrap_or("None"),
                slot.amount,
                slot.index.encode(),
                slot.time,
                slot.count
            ));
        }
        lines.push(format!("shrine_rot={}", self.shrine_rot + 1));
        lines.push(format!("shrine_check={}", flag(self.shrine_check)));
        lines.push(format!("last_shrine={}", self.last_shrine));
        for (index, slot) in self.shrine.iter().enumerate() {
            lines.push(format!(
                "shrine{}={}|{}|{}",
                index + 1,
                slot.item.map(ShrineItem::as_str).unwrap_or("None"),
                slot.amount,
                slot.index.encode()
            ));
        }
        lines.join("\n") + "\n"
    }

    pub fn decode(raw: &str) -> Option<Self> {
        let mut state = Self::default();
        let mut version = false;
        for line in raw.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line == "v1" {
                version = true;
                continue;
            }
            let (key, value) = line.split_once('=')?;
            let parse_bool = |raw: &str| match raw {
                "0" => Some(false),
                "1" => Some(true),
                _ => None,
            };
            match key {
                "blender_rot" => {
                    let slot = value.parse::<usize>().ok()?;
                    if !(1..=3).contains(&slot) {
                        return None;
                    }
                    state.blender_rot = slot - 1;
                }
                "last_blender_rot" => {
                    let slot = value.parse::<usize>().ok()?;
                    if !(1..=3).contains(&slot) {
                        return None;
                    }
                    state.last_blender_rot = slot - 1;
                }
                "blender_end" => state.blender_end = parse_bool(value)?,
                "blender_check" => state.blender_check = parse_bool(value)?,
                "timer_interval" => state.timer_interval = value.parse().ok()?,
                "shrine_rot" => {
                    let slot = value.parse::<usize>().ok()?;
                    if !(1..=2).contains(&slot) {
                        return None;
                    }
                    state.shrine_rot = slot - 1;
                }
                "shrine_check" => state.shrine_check = parse_bool(value)?,
                "last_shrine" => state.last_shrine = value.parse().ok()?,
                _ if key.starts_with("blender") => {
                    let slot = key.strip_prefix("blender")?.parse::<usize>().ok()?;
                    if !(1..=3).contains(&slot) {
                        return None;
                    }
                    let fields: Vec<&str> = value.split('|').collect();
                    if fields.len() != 5 {
                        return None;
                    }
                    let item = if fields[0].eq_ignore_ascii_case("none") {
                        None
                    } else {
                        Some(BlenderItem::parse(fields[0])?)
                    };
                    state.blender[slot - 1] = BlenderSlot {
                        item,
                        amount: fields[1].parse().ok()?,
                        index: RepeatLimit::parse(fields[2])?,
                        time: fields[3].parse().ok()?,
                        count: fields[4].parse().ok()?,
                    };
                }
                _ if key.starts_with("shrine") => {
                    let slot = key.strip_prefix("shrine")?.parse::<usize>().ok()?;
                    if !(1..=2).contains(&slot) {
                        return None;
                    }
                    let fields: Vec<&str> = value.split('|').collect();
                    if fields.len() != 3 {
                        return None;
                    }
                    let item = if fields[0].eq_ignore_ascii_case("none") {
                        None
                    } else {
                        Some(ShrineItem::parse(fields[0])?)
                    };
                    state.shrine[slot - 1] = ShrineSlot {
                        item,
                        amount: fields[1].parse().ok()?,
                        index: RepeatLimit::parse(fields[2])?,
                    };
                }
                _ => {}
            }
        }
        if !version && raw.trim().is_empty() {
            return Some(state);
        }
        Some(state)
    }

    pub fn load(account: u32) -> Self {
        let Ok(path) = state_path(account) else {
            return Self::default();
        };
        fs::read_to_string(path)
            .ok()
            .and_then(|text| Self::decode(&text))
            .unwrap_or_default()
    }

    pub fn save(&self, account: u32) -> Result<()> {
        let path = state_path(account)?;
        let parent = path.parent().context("collect state path has no parent")?;
        fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(parent)
            .with_context(|| format!("could not create {}", parent.display()))?;
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, self.encode())
            .with_context(|| format!("could not write {}", temporary.display()))?;
        fs::rename(&temporary, &path)
            .with_context(|| format!("could not replace {}", path.display()))?;
        Ok(())
    }
}

pub fn state_path(account: u32) -> Result<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .ok_or_else(|| anyhow!("neither XDG_CONFIG_HOME nor HOME is set"))?;
    Ok(base
        .join("beecro")
        .join(format!("blender_shrine-{account}.state")))
}

#[cfg(test)]
mod tests {
    use super::{BlenderItem, BlenderShrineState, RepeatLimit, ShrineItem, timer_duration};

    #[test]
    fn defaults_match_natro_sections() {
        let state = BlenderShrineState::default();
        assert_eq!(state.blender_rot, 0);
        assert_eq!(state.last_blender_rot, 0);
        assert!(state.blender_check);
        assert!(!state.blender_end);
        assert_eq!(state.timer_interval, 0);
        assert_eq!(state.shrine_rot, 0);
        assert!(!state.shrine_check);
        assert_eq!(state.last_shrine, 1);
        assert_eq!(state.blender[0].index, RepeatLimit::Count(1));
        assert_eq!(state.shrine[0].index, RepeatLimit::Count(1));
        assert_eq!(BlenderItem::ALL.len(), 20);
        assert_eq!(BlenderItem::ADD_DIALOG.len(), 19);
        assert!(!BlenderItem::ADD_DIALOG.contains(&BlenderItem::SuperSmoothie));
        assert_eq!(ShrineItem::ALL.len(), 25);
    }

    #[test]
    fn state_round_trips() {
        let mut state = BlenderShrineState::default();
        assert!(state.add_blender_slot(1, BlenderItem::FieldDice, 4, RepeatLimit::Infinite));
        state.blender[1].time = 1_700_000_000;
        state.blender[1].count = 2;
        assert!(state.add_shrine_slot(0, ShrineItem::BlueBerry, 3, RepeatLimit::Count(5)));
        state.last_shrine = 1_699_999_000;
        state.shrine_rot = 1;
        state.shrine_check = true;
        state.timer_interval = 1200;
        state.blender_end = true;
        state.blender_rot = 2;
        state.last_blender_rot = 1;
        let decoded = BlenderShrineState::decode(&state.encode()).unwrap();
        assert_eq!(decoded, state);
        assert!(BlenderShrineState::decode("blender1=None|0|bogus|0|0").is_none());
    }

    #[test]
    fn timer_labels_match_natro() {
        let mut state = BlenderShrineState::default();
        assert_eq!(state.blender_time_label(0, 100), "No Item");
        state.add_blender_slot(0, BlenderItem::Glitter, 2, RepeatLimit::Count(1));
        state.blender[0].time = 5100;
        assert_eq!(state.blender_time_label(0, 100), "1h 23m 20s");
        assert_eq!(state.blender_time_label(0, 5100), "Ready");
        assert_eq!(state.blender_amount_label(0), "(0/2) [1]");
        state.add_shrine_slot(1, ShrineItem::Oil, 7, RepeatLimit::Infinite);
        state.last_shrine = 1000;
        assert_eq!(state.shrine_time_label(1, 1000), "2h 0m 0s");
        assert_eq!(state.shrine_time_label(1, 8200), "Ready");
        assert_eq!(state.shrine_amount_label(1), "(7) [∞]");
        assert_eq!(timer_duration(59), "59s");
        assert_eq!(timer_duration(60), "1m 0s");
    }

    #[test]
    fn count_recalculation_and_resets() {
        let mut state = BlenderShrineState::default();
        state.add_blender_slot(0, BlenderItem::Glue, 5, RepeatLimit::Infinite);
        state.last_blender_rot = 0;
        state.blender_rot = 1;
        state.blender[0].time = 300 * 5 + 1000;
        state.blender[0].count = 2;
        assert!(state.update_blender_count(1000));
        assert_eq!(state.blender[0].count, 0);
        assert!(state.update_blender_count(1000 + 300 * 2));
        assert_eq!(state.blender[0].count, 2);
        state.blender_rot = 0;
        state.update_blender_count(2000);
        assert_eq!(state.blender[0].count, 0);
    }

    #[test]
    fn rotation_skips_inactive_and_disables_when_exhausted() {
        let mut state = BlenderShrineState::default();
        assert!(state.rotate_blender());
        assert!(!state.blender_check);
        state.add_blender_slot(1, BlenderItem::Oil, 1, RepeatLimit::Count(1));
        state.blender_rot = 0;
        assert!(state.rotate_blender());
        assert!(state.blender_check);
        assert_eq!(state.blender_rot, 1);

        let mut shrine = BlenderShrineState::default();
        assert!(shrine.rotate_shrine());
        assert!(!shrine.shrine_check);
        shrine.add_shrine_slot(0, ShrineItem::Pineapple, 1, RepeatLimit::Count(1));
        shrine.shrine_rot = 1;
        assert!(shrine.rotate_shrine());
        assert!(shrine.shrine_check);
        assert_eq!(shrine.shrine_rot, 0);
    }

    #[test]
    fn ready_adjust_clear_and_add_behaviors() {
        let mut state = BlenderShrineState::default();
        state.add_blender_slot(0, BlenderItem::Glue, 3, RepeatLimit::Count(2));
        state.add_blender_slot(1, BlenderItem::Oil, 2, RepeatLimit::Count(1));
        state.last_blender_rot = 0;
        state.timer_interval = 900;
        assert!(state.blender_adjust_amount(0, -1));
        assert_eq!(state.blender[0].amount, 2);
        assert_eq!(state.timer_interval, 600);
        assert!(state.blender_adjust_amount(1, -1));
        assert_eq!(state.blender[1].amount, 1);
        assert!(state.blender_ready(1));
        assert_eq!(state.blender_rot, 1);
        assert!(state.blender_end);
        assert_eq!(state.blender[1].count, 0);
        assert_eq!(state.blender[1].time, 0);
        assert!(state.blender_clear(1));
        assert_eq!(state.blender[1].item, None);
        assert_eq!(state.blender[1].amount, 0);
        assert_eq!(state.blender[1].index, RepeatLimit::Count(1));

        state.add_shrine_slot(0, ShrineItem::Sunflower, 4, RepeatLimit::Count(1));
        state.last_shrine = 1234;
        assert!(state.shrine_ready(0));
        assert_eq!(state.last_shrine, 0);
        assert_eq!(state.shrine_rot, 0);
        state.shrine_adjust_amount(0, -1);
        assert_eq!(state.shrine[0].amount, 3);
        assert!(state.shrine_clear(0));
        assert_eq!(state.shrine[0].item, None);
        assert_eq!(state.last_shrine, 0);
    }

    #[test]
    fn due_checks_and_predicted_blender_times() {
        let mut state = BlenderShrineState::default();
        assert!(state.rotate_blender());
        assert!(!state.blender_due(1000));
        assert!(!state.shrine_due(10_000));
        state.add_blender_slot(0, BlenderItem::Glue, 2, RepeatLimit::Infinite);
        state.add_blender_slot(1, BlenderItem::Oil, 3, RepeatLimit::Count(1));
        state.add_blender_slot(2, BlenderItem::SoftWax, 1, RepeatLimit::Count(1));
        state.blender[2].index = RepeatLimit::Count(0);
        state.blender_check = true;
        state.blender_rot = 0;
        state.last_blender_rot = 0;
        state.timer_interval = 600;
        assert!(state.blender_due(1000));
        state.predict_blender_times(1000);
        assert_eq!(state.blender[0].time, 1600);
        assert_eq!(state.blender[1].time, 1600 + 900);
        assert_eq!(state.blender[2].time, 0);
        state.last_shrine = 5000;
        state.shrine_check = true;
        assert!(!state.shrine_due(8600));
        assert!(state.shrine_due(8601));
    }

    #[test]
    fn collection_outcomes_mirror_natro_state_writes() {
        let mut state = BlenderShrineState::default();
        state.add_blender_slot(0, BlenderItem::Glue, 3, RepeatLimit::Infinite);
        state.add_blender_slot(1, BlenderItem::Oil, 2, RepeatLimit::Count(4));
        state.blender_rot = 0;
        state.last_blender_rot = 1;
        state.blender[1].count = 2;
        state.blender_collection_success(1000);
        assert_eq!(state.blender[1].count, 0);
        assert_eq!(state.blender[0].time, 1900);
        assert_eq!(state.blender[1].time, 1900 + 600);
        assert_eq!(state.timer_interval, 900);
        assert_eq!(state.last_blender_rot, 0);
        // Rotation lands on slot 1 and decrements the new slot's index.
        assert_eq!(state.blender_rot, 1);
        assert_eq!(state.blender[1].index, RepeatLimit::Count(3));
        assert_eq!(state.blender[0].index, RepeatLimit::Infinite);

        // Clearing the only item disables the Blender check.
        let mut no_items = BlenderShrineState::default();
        no_items.add_blender_slot(0, BlenderItem::Oil, 2, RepeatLimit::Count(1));
        assert!(!no_items.blender_collection_no_items());
        assert_eq!(no_items.blender[0], super::BlenderSlot::default());
        assert!(!no_items.blender_check);

        // Failed second attempt predicts current rotation without advancing.
        let mut failed = BlenderShrineState::default();
        failed.add_blender_slot(0, BlenderItem::Glue, 2, RepeatLimit::Count(1));
        failed.add_blender_slot(2, BlenderItem::Oil, 1, RepeatLimit::Count(1));
        failed.blender_rot = 0;
        failed.blender_collection_failed(500);
        assert_eq!(failed.blender[0].time, 1100);
        assert_eq!(failed.blender[2].time, 1400);
        assert_eq!(failed.blender_rot, 0);

        // Shrine decrements the current slot before advancing.
        let mut shrine = BlenderShrineState::default();
        shrine.add_shrine_slot(0, ShrineItem::Glue, 3, RepeatLimit::Count(2));
        shrine.add_shrine_slot(1, ShrineItem::Oil, 1, RepeatLimit::Infinite);
        shrine.shrine_rot = 0;
        shrine.shrine_collection_success();
        assert_eq!(shrine.shrine[0].index, RepeatLimit::Count(1));
        assert_eq!(shrine.shrine[1].index, RepeatLimit::Infinite);
        assert_eq!(shrine.shrine_rot, 1);
        assert!(shrine.shrine_check);
    }

    #[test]
    fn amount_adjust_never_bumps_zero() {
        let mut state = BlenderShrineState::default();
        state.add_blender_slot(0, BlenderItem::Glue, 2, RepeatLimit::Count(1));
        state.blender[0].amount = 0;
        assert!(state.blender_adjust_amount(0, -1));
        assert_eq!(state.blender[0].amount, 0);
        state.add_shrine_slot(0, ShrineItem::Oil, 1, RepeatLimit::Count(1));
        state.shrine[0].amount = 0;
        assert!(state.shrine_adjust_amount(0, -1));
        assert_eq!(state.shrine[0].amount, 0);
    }
}
