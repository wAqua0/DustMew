#![windows_subsystem = "windows"]
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs::{self, File},
    io::{self, Write},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
mod background;
mod cleaner;
mod discovery;
mod rules;
mod scanner;
mod settings;
use rules::*;
use settings::*;
fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
fn from_wide(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|v| *v == 0).unwrap_or(s.len())])
}
mod draw;
mod drivers;
mod finder;
mod hangs;
#[path = "../tests/inspection.rs"]
mod inspection;
mod language;
mod log_view;
mod logs;
mod motion;
mod recycle;
mod tray;
mod ui;
mod update;
mod view;
mod window;
fn main() {
    unsafe { window::run() }
}
#[cfg(test)]
#[path = "../tests/regression.rs"]
mod regression;
#[cfg(test)]
#[path = "../tests/safety.rs"]
mod safety;
