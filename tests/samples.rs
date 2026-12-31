// shutterdev-raw-helper - reads camera RAW files for other programs.
// Copyright (C) 2026 ShutterDev
//
// This program is free software; you can redistribute it and/or modify it
// under the terms of the GNU Lesser General Public License as published by
// the Free Software Foundation, version 2.1 only. See the file LICENSE.

//! Memora HDR row H47 (3): every RAW file of the owner's sample folders
//! (only read; not in git; a folder that is missing is said, not silent):
//!
//! - the colour balance of the developed picture (red / green and blue /
//!   green of the mean, linear, clipped to 0..1, every 7th pixel) against
//!   the camera's own preview (its 8-bit values made linear with the power
//!   2.2) - for pictures whose colour pattern is not 2 x 2 both before (as
//!   rawler 0.7.2 develops them, `decoder=rawler`) and after (the helper's
//!   own choice);
//! - a list of what does not open and why;
//! - the camera data found (`camera`: capture time, shutter time, aperture,
//!   ISO, lens).
//!
//! Long (about 10 minutes for the 270 files on the owner's PC), so it runs
//! only when asked:
//!
//!     cargo test --release --test samples -- --ignored --nocapture
//!
//! The table goes to the screen and to `target\tmp\samples.csv`. The test
//! fails when a picture whose pattern is not 2 x 2 is not developed by
//! rawler 0.8.0, or when its colours after are not closer to the preview
//! than before.
//!
//! Known limits (only named here, row H47): rawler 0.8.0 does not know the
//! Pentax K20D and K200D (rawler 0.7.2 neither, on these samples), and finds
//! no white balance for the Canon PowerShot G9; rawloader (the kind with the
//! build option) gives the white balance 0 for 10 Olympus models. The Kodak
//! C330 `.RAW` sample is known to no decoder.

mod common;

use std::path::{Path, PathBuf};

use common::start;

/// The RAW endings looked at (the other files of the folders - lists, ZIPs,
/// RapidRAW's side files - are not RAW files).
const RAW: [&str; 24] = ["dng", "arw", "cr2", "cr3", "crw", "nef", "nrw", "orf", "ori", "raf", "rw2", "rwl", "pef", "srw", "erf", "iiq", "kdc", "dcr", "mrw", "sr2", "srf", "3fr", "mos", "raw"];

/// The three sample folders of the owner's PC, found from this folder
/// (the folder three levels up holds them), or the folders named by
/// SHUTTERDEV_RAW_SAMPLE_FOLDERS (separated by `;`).
fn folders() -> Vec<PathBuf> {
    if let Some(list) = std::env::var_os("SHUTTERDEV_RAW_SAMPLE_FOLDERS") {
        return list.to_string_lossy().split(';').filter(|s| !s.is_empty()).map(PathBuf::from).collect();
    }
    let up = PathBuf::from(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3).expect("the folder above the projects").to_path_buf();
    vec![up.join("memora-0.1.1").join("target").join("raw_test_set"), up.join("RAW_Samples"), up.join("RAW Samples")]
}

fn files_of(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut here: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    here.sort();
    for p in here {
        if p.is_dir() {
            files_of(&p, out);
        } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| RAW.contains(&x.to_ascii_lowercase().as_str())) {
            out.push(p);
        }
    }
}

fn floats(payload: &[u8]) -> Vec<f32> {
    payload.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

/// Red / green and blue / green of the mean of every 7th pixel (clipped).
fn balance_of_develop(payload: &[u8]) -> Option<(f64, f64)> {
    let v = floats(payload);
    let mut sum = [0f64; 3];
    for p in v.chunks_exact(3).step_by(7) {
        for k in 0..3 {
            sum[k] += f64::from(p[k].clamp(0.0, 1.0));
        }
    }
    (sum[1] > 0.0).then(|| (sum[0] / sum[1], sum[2] / sum[1]))
}

/// The same of an 8-bit preview made linear (power 2.2).
fn balance_of_preview(payload: &[u8], pixel: &str) -> Option<(f64, f64)> {
    let step = match pixel {
        "rgb8" => 3,
        "rgba8" => 4,
        _ => return None,
    };
    let mut sum = [0f64; 3];
    for p in payload.chunks_exact(step).step_by(7) {
        for k in 0..3 {
            sum[k] += (f64::from(p[k]) / 255.0).powf(2.2);
        }
    }
    (sum[1] > 0.0).then(|| (sum[0] / sum[1], sum[2] / sum[1]))
}

/// How far two balances lie apart, in stops (the larger of both ratios).
fn apart(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 / b.0).log2().abs().max((a.1 / b.1).log2().abs())
}

#[test]
#[ignore]
fn every_sample_file_colour_balance_failures_and_camera_data() {
    let mut files = Vec::new();
    for dir in folders() {
        if !dir.is_dir() {
            println!("SKIPPED the folder {} (said, not silent): it is not on this PC", dir.display());
            continue;
        }
        files_of(&dir, &mut files);
    }
    if files.is_empty() {
        println!("SKIPPED (said, not silent): no sample folder on this PC");
        return;
    }
    let mut h = start();
    let mut id = 0u64;
    let mut next = || {
        id += 1;
        id.to_string()
    };
    let mut csv = String::from("file,kind,decoder,cfa_size,size,develop_rg,develop_bg,before_rg,before_bg,preview_rg,preview_bg,apart_after,apart_before,date,shutter,aperture,iso,lens,failure\r\n");
    let mut problems: Vec<String> = Vec::new();
    for file in &files {
        let path = file.to_str().unwrap();
        let name = file.file_name().unwrap().to_string_lossy().replace(',', ";");
        let kind = file.extension().unwrap().to_string_lossy().to_ascii_uppercase();
        let camera = h.ask("camera", &[("id", &next()), ("source", "path"), ("path", path)], &[]);
        let cam = |k: &str| if camera.name == "ok" { camera.get(k).unwrap_or("").replace(',', ";") } else { String::new() };
        let camera_cells = format!("{},{},{},{},{}", cam("date_time_original"), cam("exposure_time"), cam("fnumber"), if cam("iso_speed_ratings").is_empty() { cam("iso_speed") } else { cam("iso_speed_ratings") }, cam("lens"));
        let preview = h.ask("preview", &[("id", &next()), ("source", "path"), ("path", path)], &[]);
        let shown = if preview.name == "ok" { balance_of_preview(&preview.payload, preview.get("pixel").unwrap_or("")) } else { None };
        let open = h.ask("open", &[("id", &next()), ("source", "path"), ("path", path)], &[]);
        if open.name != "ok" {
            let why = format!("{}: {}", open.get("stage").unwrap_or("?"), open.get("message").unwrap_or("?")).replace(',', ";");
            println!("DOES NOT OPEN {name}: {why}");
            csv.push_str(&format!("{name},{kind},,,,,,,,,,,,{camera_cells},{why}\r\n"));
            continue;
        }
        let decoder = open.get("decoder").unwrap_or("").to_string();
        let cfa = open.get("cfa_size").unwrap_or("").to_string();
        let handle = open.get("handle").unwrap().to_string();
        let d = h.ask("develop", &[("id", &next()), ("handle", &handle), ("close", "yes")], &[]);
        let after = if d.name == "ok" && d.get("kind") == Some("three") { balance_of_develop(&d.payload) } else { None };
        let failure = if d.name == "ok" { String::new() } else { format!("develop {}: {}", d.get("stage").unwrap_or("?"), d.get("message").unwrap_or("?")).replace(',', ";") };
        let size = format!("{}x{}", d.get("width").unwrap_or("?"), d.get("height").unwrap_or("?"));
        // Before: as rawler 0.7.2 develops it (only where the choice differs).
        let mut before = None;
        if cfa != "2 2" && open.get("photometric") == Some("cfa") {
            let o = h.ask("open", &[("id", &next()), ("source", "path"), ("path", path), ("decoder", "rawler")], &[]);
            if o.name == "ok" {
                let b = h.ask("develop", &[("id", &next()), ("handle", o.get("handle").unwrap()), ("close", "yes")], &[]);
                before = if b.name == "ok" { balance_of_develop(&b.payload) } else { None };
            }
            if decoder != "rawler08" {
                problems.push(format!("{name}: colour pattern {cfa} not developed by rawler 0.8.0 ({decoder})"));
            }
            if let (Some(a), Some(b), Some(p)) = (after, before, shown) {
                if apart(a, p) >= apart(b, p) {
                    problems.push(format!("{name}: after ({:.2} {:.2}) not closer to the preview ({:.2} {:.2}) than before ({:.2} {:.2})", a.0, a.1, p.0, p.1, b.0, b.1));
                }
            }
        }
        let two = |v: Option<(f64, f64)>| v.map(|(r, b)| format!("{r:.2},{b:.2}")).unwrap_or_else(|| ",".to_string());
        let gap = |v: Option<(f64, f64)>| match (v, shown) {
            (Some(v), Some(p)) => format!("{:.2}", apart(v, p)),
            _ => String::new(),
        };
        println!("{name} [{kind}] {decoder} cfa {cfa} {size}: develop {} | before {} | preview {} | camera {camera_cells} {failure}", two(after), two(before), two(shown));
        csv.push_str(&format!("{name},{kind},{decoder},{cfa},{size},{},{},{},{},{},{camera_cells},{failure}\r\n", two(after), two(before), two(shown), gap(after), gap(before)));
    }
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("samples.csv");
    std::fs::write(&out, csv).unwrap();
    println!("{} files; table: {}", files.len(), out.display());
    assert!(problems.is_empty(), "{problems:#?}");
}
