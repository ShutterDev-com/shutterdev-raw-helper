// shutterdev-raw-helper - reads camera RAW files for other programs.
// Copyright (C) 2026 ShutterDev
//
// This program is free software; you can redistribute it and/or modify it
// under the terms of the GNU Lesser General Public License as published by
// the Free Software Foundation, version 2.1 only. See the file LICENSE.

//! Memora HDR row H44, the promise to Memora HDR: this helper answers every
//! request HDR asks exactly as helper 0.1.0 does - the same pictures and
//! values, bit for bit. Helper 0.1.0 is built from its source ZIP
//! (`installer\output\shutterdev-raw-helper-0.1.0-source.zip` of Memora HDR,
//! unpacked into a scratch folder by `tools\baseline-0.1.0.ps1`); both
//! helpers are asked the same requests side by side.
//!
//! Every key of 0.1.0's answer must come back with the same value (only
//! `version` differs, and since row H47 the list of decoders, which always
//! holds rawler 0.8.0), every payload byte for byte; a new key may only be
//! one of the keys interface 1 added in 0.2.0. Deliberate differences: the
//! develop of a LINEAR picture (HDR refuses those before any develop), whose
//! default crop 0.1.0 put at the wrong place - shown here too; and (row H47)
//! pictures whose colour pattern is not 2 x 2 and files rawler 0.7.2 does
//! not know, which rawler 0.8.0 reads now - none of them is in the test
//! sets (all 2 x 2 DNG files), see tests\h47.rs.

mod common;

use std::path::PathBuf;

use common::{is_window_at, start, start_exe, three_floats, Answer, Helper, LinearDng};

/// Helper 0.1.0 as `tools\baseline-0.1.0.ps1` builds it, or the file named
/// by SHUTTERDEV_RAW_HELPER_0_1_0.
fn baseline() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SHUTTERDEV_RAW_HELPER_0_1_0") {
        return Some(PathBuf::from(p));
    }
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let exe = here.parent()?.join("target").join("h44-baseline").join("shutterdev-raw-helper-0.1.0").join("target").join("release").join(if cfg!(windows) { "shutterdev-raw-helper.exe" } else { "shutterdev-raw-helper" });
    exe.is_file().then_some(exe)
}

/// The keys interface 1 added in helper 0.2.0, by request.
fn new_keys(request: &str) -> &'static [&'static str] {
    match request {
        "hello" => &["requests", "workers"],
        "camera" => &["photometric", "create_date", "lens"],
        _ => &[],
    }
}

/// Asks both helpers the same request and checks the answers are the same.
fn same(old: &mut Helper, new: &mut Helper, what: &str, name: &str, fields: &[(&str, &str)], payload: &[u8]) -> (Answer, Answer) {
    let a = old.ask(name, fields, payload);
    let b = new.ask(name, fields, payload);
    assert_eq!(a.name, b.name, "{what}: {name} answered {} by 0.1.0, {} now ({:?})", a.name, b.name, b.get("message"));
    for (k, v) in &a.fields {
        // The version differs, and the list of decoders (row H47).
        if k == "version" || k == "decoders" {
            continue;
        }
        assert_eq!(b.get(k), Some(v.as_str()), "{what}: {name}: the key `{k}` differs from 0.1.0");
    }
    for (k, _) in &b.fields {
        assert!(a.get(k).is_some() || new_keys(name).contains(&k.as_str()), "{what}: {name}: a key 0.1.0 did not give and 0.2.0 did not add: `{k}`");
    }
    assert!(a.payload.len() == b.payload.len() && a.payload == b.payload, "{what}: {name}: the payload differs from 0.1.0 ({} and {} bytes)", a.payload.len(), b.payload.len());
    (a, b)
}

/// Asks both helpers a request on their own handle of the same picture;
/// the answers must be the same, keys, values and payload. The payload size.
fn both(old: &mut Helper, new: &mut Helper, what: &str, (ho, hn): (&str, &str), name: &str, extra: &[(&str, &str)]) -> usize {
    let id = format!("{}", 500 + extra.len());
    let mut fo = vec![("id", id.as_str()), ("handle", ho)];
    let mut fnew = vec![("id", id.as_str()), ("handle", hn)];
    fo.extend_from_slice(extra);
    fnew.extend_from_slice(extra);
    let a = old.ask(name, &fo, &[]);
    let b = new.ask(name, &fnew, &[]);
    assert_eq!((a.name.as_str(), &a.fields), (b.name.as_str(), &b.fields), "{what}: {name} {extra:?}: other keys or values than 0.1.0");
    assert!(a.payload == b.payload, "{what}: {name} {extra:?}: the payload differs from 0.1.0 ({} bytes)", a.payload.len());
    a.payload.len()
}

#[test]
fn every_answer_hdr_asks_is_the_same_as_helper_0_1_0() {
    let Some(exe) = baseline() else {
        println!("SKIPPED (said, not silent): helper 0.1.0 is not built - run raw-helper\\tools\\baseline-0.1.0.ps1 first (or set SHUTTERDEV_RAW_HELPER_0_1_0)");
        return;
    };
    let mut old = start_exe(&exe, &[]);
    let mut new = start();
    let (a, b) = same(&mut old, &mut new, "hello", "hello", &[("id", "1")], &[]);
    assert_eq!(a.get("version"), Some("0.1.0"), "the baseline is not helper 0.1.0");
    assert_eq!(b.get("version"), Some(env!("CARGO_PKG_VERSION")));
    assert_eq!(a.get("decoders"), Some("rawler 0.7.2"));
    assert!(b.get("decoders").unwrap_or_default().starts_with("rawler 0.7.2, rawler08 0.8.0"), "{:?}", b.get("decoders"));

    // Wrong requests and broken files: the same words.
    same(&mut old, &mut new, "wrong", "paint", &[("id", "2")], &[]);
    same(&mut old, &mut new, "wrong", "develop", &[("id", "3"), ("handle", "99")], &[]);
    same(&mut old, &mut new, "broken", "open", &[("id", "4"), ("source", "bytes")], b"II*\0this is no RAW file");
    same(&mut old, &mut new, "broken", "preview", &[("id", "5"), ("source", "bytes")], b"nothing");
    same(&mut old, &mut new, "missing", "open", &[("id", "6"), ("source", "path"), ("path", "Z:\\no\\such\\file.dng")], &[]);
    // (An unknown decoder: its words list the decoders inside, which differ
    // since row H47; the stage is the same.)
    let a = old.ask("camera", &[("id", "7"), ("source", "bytes"), ("decoder", "libraw")], b"nothing");
    let b = new.ask("camera", &[("id", "7"), ("source", "bytes"), ("decoder", "libraw")], b"nothing");
    assert_eq!((a.name.as_str(), a.get("stage")), (b.name.as_str(), b.get("stage")), "unknown decoder");

    // One RAW file of each folder of the test sets; all of them with
    // SHUTTERDEV_SAME_ALL=1 (239 DNG files on the owner's PC, about 15 min).
    let files = if std::env::var_os("SHUTTERDEV_SAME_ALL").is_some() { common::all_raw_files_of_the_test_sets() } else { common::raw_files_of_the_test_sets() };
    if files.is_empty() {
        println!("SKIPPED the real-file part (said, not silent): no RAW file of the test sets on this PC");
    }
    let mut id = 100u64;
    let mut next = || {
        id += 1;
        id.to_string()
    };
    for file in &files {
        let path = file.to_str().unwrap();
        let id = next();
        let (camera, _) = same(&mut old, &mut new, path, "camera", &[("id", &id), ("source", "path"), ("path", path)], &[]);
        let id = next();
        let (preview, _) = same(&mut old, &mut new, path, "preview", &[("id", &id), ("source", "path"), ("path", path)], &[]);
        // `open` gives a handle of each helper; the numbers may differ.
        let id = next();
        let o = old.ask("open", &[("id", &id), ("source", "path"), ("path", path)], &[]);
        let n = new.ask("open", &[("id", &id), ("source", "path"), ("path", path)], &[]);
        assert_eq!(o.name, n.name, "{path}: open");
        for (k, v) in &o.fields {
            if k != "handle" {
                assert_eq!(n.get(k), Some(v.as_str()), "{path}: open: the key `{k}` differs from 0.1.0");
            }
        }
        assert_eq!(o.fields.len(), n.fields.len(), "{path}: open gives other keys");
        if o.name != "ok" {
            continue;
        }
        let (ho, hn) = (o.get("handle").unwrap().to_string(), n.get("handle").unwrap().to_string());
        let sensor_bytes = both(&mut old, &mut new, path, (&ho, &hn), "sensor", &[]);
        // As Memora HDR asks: the series' white balance and keep_highlights.
        let wb = o.get("wb_as_shot").unwrap_or("1 1 1 NaN").replace("NaN", "1");
        let developed = both(&mut old, &mut new, path, (&ho, &hn), "develop", &[("keep_highlights", "yes"), ("wb", &wb)]);
        both(&mut old, &mut new, path, (&ho, &hn), "develop", &[]);
        both(&mut old, &mut new, path, (&ho, &hn), "develop", &[("keep_highlights", "yes"), ("transfer", "pipe"), ("close", "yes")]);
        println!("{path}: the same: camera ({} keys), preview ({} bytes), open, sensor ({sensor_bytes} bytes), develop x3 ({developed} bytes)", camera.fields.len(), preview.payload.len());
    }

    // The made-up linear DNG: everything the same but its develop.
    let dng = LinearDng::standard();
    let bytes = dng.bytes();
    same(&mut old, &mut new, "linear", "camera", &[("id", "900"), ("source", "bytes")], &bytes);
    let o = old.ask("open", &[("id", "901"), ("source", "bytes")], &bytes);
    let n = new.ask("open", &[("id", "901"), ("source", "bytes")], &bytes);
    assert_eq!(o.fields.iter().filter(|(k, _)| k != "handle").collect::<Vec<_>>(), n.fields.iter().filter(|(k, _)| k != "handle").collect::<Vec<_>>(), "linear: open");
    let a = old.ask("develop", &[("id", "902"), ("handle", o.get("handle").unwrap())], &[]);
    let b = new.ask("develop", &[("id", "902"), ("handle", n.get("handle").unwrap())], &[]);
    assert_eq!((a.get("width"), a.get("height")), (b.get("width"), b.get("height")));
    let (x0, y0) = dng.crop_corner();
    assert!(is_window_at(&three_floats(&a.payload), 4, 3, 1, 1, LinearDng::value), "helper 0.1.0 put the crop of a linear DNG at (1, 1) (the fault 0.2.0 repairs)");
    assert!(is_window_at(&three_floats(&b.payload), 4, 3, x0, y0, LinearDng::value), "0.2.0 does not cut a linear DNG at its default crop");
}
