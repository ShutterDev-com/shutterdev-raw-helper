// shutterdev-raw-helper - reads camera RAW files for other programs.
// Copyright (C) 2026 ShutterDev
//
// This program is free software; you can redistribute it and/or modify it
// under the terms of the GNU Lesser General Public License as published by
// the Free Software Foundation, version 2.1 only. See the file LICENSE.

//! Memora HDR row H44 (helper 0.2.0, still interface 1): `hello` names its
//! requests and workers, the start argument `--workers=<n>`, linear DNGs
//! developed without rawler's demosaic step (also after `replace`), the
//! request `replace`, the new keys of `camera`, and the decoders that are
//! build options (`rawler08`, `rawloader`). Every test here works on a
//! made-up linear DNG written by the test itself; real RAW files of the
//! owner's test sets are used only where said.

mod common;

use common::{is_window_at, start, start_exe, three_floats, LinearDng};

/// Every request this helper knows, in the order `hello` names them.
const REQUESTS: &str = "hello open sensor develop preview camera replace close release end";

#[test]
fn hello_names_its_requests_and_its_workers() {
    let mut h = start();
    let a = h.ask("hello", &[("id", "1")], &[]);
    assert_eq!(a.name, "ok");
    assert_eq!(a.get("interface"), Some("1"), "the interface stays 1");
    assert_eq!(a.get("version"), Some("0.2.0"));
    assert_eq!(a.get("requests"), Some(REQUESTS));
    assert_eq!(a.get("workers"), Some("3"), "3 workers without --workers");
    // Row H47: rawler 0.8.0 is always inside.
    #[cfg(not(feature = "rawloader"))]
    assert_eq!(a.get("decoders"), Some("rawler 0.7.2, rawler08 0.8.0"), "without the build option both rawlers are inside");
    assert!(a.get("decoders").unwrap_or_default().contains("rawler08 0.8.0"), "{:?}", a.get("decoders"));
    #[cfg(feature = "rawloader")]
    assert!(a.get("decoders").unwrap_or_default().contains("rawloader 0.37.1"), "{:?}", a.get("decoders"));
    assert!(a.get("decoders").unwrap_or_default().starts_with("rawler 0.7.2"), "the own decoder comes first");
}

#[test]
fn the_number_of_workers_is_a_start_argument() {
    for n in ["1", "5", "16"] {
        let arg = format!("--workers={n}");
        let mut h = start_exe(&common::own_exe(), &[&arg]);
        let a = h.ask("hello", &[("id", "1")], &[]);
        assert_eq!((a.name.as_str(), a.get("workers")), ("ok", Some(n)), "{arg}");
        // And it reads files with that many workers.
        let open = h.ask("open", &[("id", "2"), ("source", "bytes")], &LinearDng::standard().bytes());
        assert_eq!(open.name, "ok", "{arg}: {:?}", open.get("message"));
    }
    // A number outside 1 to 16, or no number: the helper ends at once with
    // exit code 2 (it is a mistake of the program that starts it).
    for bad in ["--workers=0", "--workers=17", "--workers=x", "--workers=", "--workers=-1"] {
        let mut h = start_exe(&common::own_exe(), &[bad]);
        assert_eq!(h.ended(), Some(2), "{bad} did not end the helper with exit code 2");
    }
}

#[test]
fn a_linear_dng_is_developed_without_demosaic_and_cut_at_its_own_crop() {
    let dng = LinearDng::standard();
    let mut h = start();
    let open = h.ask("open", &[("id", "1"), ("source", "bytes")], &dng.bytes());
    assert_eq!(open.name, "ok", "{:?}", open.get("message"));
    assert_eq!((open.get("photometric"), open.get("cpp"), open.get("width"), open.get("height")), (Some("linear"), Some("3"), Some("8"), Some("6")));
    let (x0, y0) = dng.crop_corner();
    assert_eq!(open.get("crop_area"), Some(format!("{x0} {y0} 4 3").as_str()), "rawler's crop of the whole picture");
    let handle = open.get("handle").unwrap().to_string();
    for keep in ["yes", "no"] {
        let d = h.ask("develop", &[("id", "2"), ("handle", &handle), ("keep_highlights", keep)], &[]);
        assert_eq!(d.name, "ok", "{:?}", d.get("message"));
        assert_eq!((d.get("kind"), d.get("width"), d.get("height")), (Some("three"), Some("4"), Some("3")));
        let pixels = three_floats(&d.payload);
        // Helper 0.1.0 kept the demosaic step for linear pictures, and rawler
        // then counted the crop from the active area's corner although no
        // active area was cut: the picture came from (1, 1).
        assert!(!is_window_at(&pixels, 4, 3, 1, 1, LinearDng::value), "keep_highlights={keep}: the crop is counted from the active area's corner (the demosaic step was not left out)");
        assert!(is_window_at(&pixels, 4, 3, x0, y0, LinearDng::value), "keep_highlights={keep}: the developed picture is not the default crop at ({x0}, {y0})");
    }
    // Without an active area rawler's crop is the default crop as it stands.
    let plain = LinearDng { active: None, ..LinearDng::standard() };
    let open = h.ask("open", &[("id", "3"), ("source", "bytes")], &plain.bytes());
    assert_eq!(open.name, "ok", "{:?}", open.get("message"));
    let d = h.ask("develop", &[("id", "4"), ("handle", open.get("handle").unwrap()), ("close", "yes")], &[]);
    assert_eq!((d.name.as_str(), d.get("width"), d.get("height")), ("ok", Some("4"), Some("3")));
    assert!(is_window_at(&three_floats(&d.payload), 4, 3, 1, 1, LinearDng::value), "without an active area the crop starts at (1, 1)");
}

#[test]
fn camera_of_a_linear_dng_says_photometric_and_create_date_without_decoding() {
    let dng = LinearDng::standard();
    let mut h = start();
    let camera = h.ask("camera", &[("id", "1"), ("source", "bytes")], &dng.bytes());
    assert_eq!(camera.name, "ok", "{:?}", camera.get("message"));
    assert_eq!(camera.get("photometric"), Some("linear"));
    assert_eq!(camera.get("create_date"), Some("2026:12:30 10:11:12"));
    assert_eq!(camera.get("lens"), None, "a missing key means unknown: rawler's lens list knows no lens here");
    let open = h.ask("open", &[("id", "2"), ("source", "bytes")], &dng.bytes());
    for key in ["width", "height", "active_area", "crop_area", "photometric"] {
        assert_eq!(camera.get(key), open.get(key), "`{key}` of camera differs from open");
    }
}

/// `camera` says the same `photometric` as `open` for every RAW kind of the
/// owner's test sets (not in git; said when missing).
#[test]
fn camera_says_the_photometric_of_open_for_the_test_sets() {
    let files = common::raw_files_of_the_test_sets();
    if files.is_empty() {
        println!("SKIPPED (said, not silent): no RAW file of the test sets on this PC");
        return;
    }
    let mut h = start();
    for (n, file) in files.iter().enumerate() {
        let path = file.to_str().unwrap();
        let camera = h.ask("camera", &[("id", &(3 * n + 1).to_string()), ("source", "path"), ("path", path)], &[]);
        let open = h.ask("open", &[("id", &(3 * n + 2).to_string()), ("source", "path"), ("path", path)], &[]);
        assert_eq!((camera.name.as_str(), open.name.as_str()), ("ok", "ok"), "{path}");
        assert!(camera.get("photometric").is_some(), "{path}: camera says no photometric");
        assert_eq!(camera.get("photometric"), open.get("photometric"), "{path}");
        if let Some(lens) = camera.get("lens") {
            assert!(!lens.trim().is_empty() && lens.trim() == lens, "{path}: lens {lens:?}");
        }
        println!("{path}: photometric {:?}, create_date {:?}, lens {:?}", camera.get("photometric"), camera.get("create_date"), camera.get("lens"));
        assert_eq!(h.ask("close", &[("id", &(3 * n + 3).to_string()), ("handle", open.get("handle").unwrap())], &[]).name, "ok");
    }
}

/// The values of the replacing picture: grey, different everywhere.
fn value2(x: u32, y: u32) -> u16 {
    (50 * (3 + 2 * x + 9 * y)) as u16
}

fn grey_u16(w: u32, h: u32, value: fn(u32, u32) -> u16) -> Vec<u8> {
    let mut v = Vec::new();
    for y in 0..h {
        for x in 0..w {
            for _ in 0..3 {
                v.extend_from_slice(&value(x, y).to_le_bytes());
            }
        }
    }
    v
}

#[test]
fn replace_puts_new_sensor_values_size_areas_and_levels_into_an_open_picture() {
    let mut h = start();
    let open = h.ask("open", &[("id", "1"), ("source", "bytes")], &LinearDng::standard().bytes());
    let handle = open.get("handle").unwrap().to_string();
    let r = h.ask(
        "replace",
        &[("id", "2"), ("handle", &handle), ("width", "4"), ("height", "3"), ("sample", "u16"), ("active_area", "none"), ("crop_area", "1 1 2 2"), ("white_levels", "65535 65535 65535"), ("black_levels", "0/1 0/1 0/1"), ("black_pattern", "1 1 3")],
        &grey_u16(4, 3, value2),
    );
    assert_eq!(r.name, "ok", "{:?}", r.get("message"));
    assert_eq!((r.get("handle"), r.get("width"), r.get("height"), r.get("crop_area"), r.get("active_area")), (Some(handle.as_str()), Some("4"), Some("3"), Some("1 1 2 2"), None));
    assert_eq!((r.get("photometric"), r.get("data"), r.get("decoder")), (Some("linear"), Some("integer"), Some("rawler")));
    let s = h.ask("sensor", &[("id", "3"), ("handle", &handle)], &[]);
    assert_eq!(s.payload, grey_u16(4, 3, value2), "the sensor values are the replaced ones");
    // `develop` after `replace`: still no demosaic, the new crop.
    let d = h.ask("develop", &[("id", "4"), ("handle", &handle), ("keep_highlights", "yes")], &[]);
    assert_eq!((d.name.as_str(), d.get("width"), d.get("height")), ("ok", Some("2"), Some("2")), "{:?}", d.get("message"));
    assert!(is_window_at(&three_floats(&d.payload), 2, 2, 1, 1, value2), "after replace the picture is not the new crop at (1, 1)");
    // 32-bit floating point values are taken too.
    let floats: Vec<u8> = (0..4 * 3 * 3).flat_map(|k| ((k / 3) as f32 / 100.0 + 0.01).to_le_bytes()).collect();
    let r = h.ask("replace", &[("id", "5"), ("handle", &handle), ("width", "4"), ("height", "3"), ("sample", "f32"), ("white_levels", "1 1 1")], &floats);
    assert_eq!((r.name.as_str(), r.get("data")), ("ok", Some("float")), "{:?}", r.get("message"));
    let s = h.ask("sensor", &[("id", "6"), ("handle", &handle)], &[]);
    assert_eq!((s.get("sample"), s.payload.clone()), (Some("f32"), floats));
}

#[test]
fn a_refused_replace_leaves_the_open_picture_as_it_was() {
    let mut h = start();
    let open = h.ask("open", &[("id", "1"), ("source", "bytes")], &LinearDng::standard().bytes());
    let handle = open.get("handle").unwrap().to_string();
    let before = h.ask("develop", &[("id", "2"), ("handle", &handle), ("keep_highlights", "yes")], &[]);
    let sensor_before = h.ask("sensor", &[("id", "3"), ("handle", &handle)], &[]).payload;
    let full = grey_u16(8, 6, value2);
    let small = grey_u16(4, 3, value2);
    let short = full[..full.len() - 1].to_vec();
    let mut long = full.clone();
    long.extend_from_slice(&[0, 0]);
    let h8 = handle.as_str();
    type Case<'a> = (&'a str, Vec<(&'a str, &'a str)>, &'a Vec<u8>);
    let cases: Vec<Case> = vec![
        ("payload one byte short", vec![("width", "8"), ("height", "6"), ("sample", "u16")], &short),
        ("payload one value too long", vec![("width", "8"), ("height", "6"), ("sample", "u16")], &long),
        ("f32 with the bytes of u16", vec![("width", "8"), ("height", "6"), ("sample", "f32")], &full),
        ("no width", vec![("height", "6"), ("sample", "u16")], &full),
        ("width 0", vec![("width", "0"), ("height", "6"), ("sample", "u16")], &full),
        ("no sample", vec![("width", "8"), ("height", "6")], &full),
        ("unknown sample", vec![("width", "8"), ("height", "6"), ("sample", "u8")], &full),
        ("other values per pixel", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("cpp", "1")], &full),
        ("a size that overflows", vec![("width", "4294967296"), ("height", "4294967296"), ("sample", "u16")], &full),
        ("crop outside", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("crop_area", "6 4 4 3")], &full),
        ("active area outside", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("active_area", "0 0 9 6")], &full),
        ("crop of no size", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("crop_area", "1 1 0 2")], &full),
        ("crop of three numbers", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("crop_area", "1 1 2")], &full),
        ("smaller, the old crop no longer fits", vec![("width", "4"), ("height", "3"), ("sample", "u16")], &small),
        ("white at black", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("white_levels", "0 0 0")], &full),
        ("black above white", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("black_levels", "70000/1 0/1 0/1")], &full),
        ("black divided by zero", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("black_levels", "1/0 0/1 0/1")], &full),
        ("too few black levels", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("black_levels", "0/1 0/1")], &full),
        ("a black pattern of other values per pixel", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("black_levels", "0/1"), ("black_pattern", "1 1 1")], &full),
        ("no white level", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("white_levels", "")], &full),
        ("a word as white level", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("white_levels", "white white white")], &full),
    ];
    for (n, (what, extra, payload)) in cases.iter().enumerate() {
        let id = (10 + n).to_string();
        let mut fields = vec![("id", id.as_str()), ("handle", h8)];
        fields.extend(extra.iter().copied());
        let a = h.ask("replace", &fields, payload);
        assert_eq!((a.name.as_str(), a.get("stage")), ("error", Some("request")), "{what}: {:?}", a.get("message"));
        assert!(!a.get("message").unwrap_or_default().is_empty(), "{what}: no words");
    }
    for (what, fields) in [("no handle", vec![("id", "50"), ("width", "8"), ("height", "6"), ("sample", "u16")]), ("no such picture", vec![("id", "51"), ("handle", "999"), ("width", "8"), ("height", "6"), ("sample", "u16")])] {
        let a = h.ask("replace", &fields, &full);
        assert_eq!((a.name.as_str(), a.get("stage")), ("error", Some("request")), "{what}");
    }
    let after = h.ask("develop", &[("id", "60"), ("handle", &handle), ("keep_highlights", "yes")], &[]);
    assert_eq!((after.get("width"), after.get("height")), (before.get("width"), before.get("height")));
    assert!(after.payload == before.payload, "a refused replace changed the picture");
    assert!(h.ask("sensor", &[("id", "61"), ("handle", &handle)], &[]).payload == sensor_before, "a refused replace changed the sensor values");
}

#[test]
fn a_decoder_that_is_not_built_in_is_refused_and_a_built_in_one_answers() {
    let dng = LinearDng::standard().bytes();
    let mut h = start();
    {
        let a = h.ask("open", &[("id", "1"), ("source", "bytes"), ("decoder", "libraw")], &dng);
        assert_eq!((a.name.as_str(), a.get("stage")), ("error", Some("request")), "libraw is not built in");
    }
    #[cfg(not(feature = "rawloader"))]
    {
        let a = h.ask("camera", &[("id", "2"), ("source", "bytes"), ("decoder", "rawloader")], &dng);
        assert_eq!((a.name.as_str(), a.get("stage")), ("error", Some("request")), "rawloader is not built in");
    }
    {
        // rawler 0.8.0 beside 0.7.2 (always, row H47): the same linear
        // rule, its own name.
        let open = h.ask("open", &[("id", "3"), ("source", "bytes"), ("decoder", "rawler08")], &dng);
        assert_eq!((open.name.as_str(), open.get("decoder")), ("ok", Some("rawler08")), "{:?}", open.get("message"));
        let handle = open.get("handle").unwrap().to_string();
        // A handle belongs to its decoder.
        let a = h.ask("sensor", &[("id", "4"), ("handle", &handle), ("decoder", "rawler")], &[]);
        assert_eq!((a.name.as_str(), a.get("stage")), ("error", Some("request")), "a rawler08 picture read as rawler");
        let d = h.ask("develop", &[("id", "5"), ("handle", &handle), ("keep_highlights", "yes")], &[]);
        assert_eq!((d.name.as_str(), d.get("decoder"), d.get("width"), d.get("height")), ("ok", Some("rawler08"), Some("4"), Some("3")), "{:?}", d.get("message"));
        let (x0, y0) = LinearDng::standard().crop_corner();
        assert!(is_window_at(&three_floats(&d.payload), 4, 3, x0, y0, LinearDng::value), "rawler08: not the default crop");
        let r = h.ask("replace", &[("id", "6"), ("handle", &handle), ("width", "4"), ("height", "3"), ("sample", "u16"), ("active_area", "none"), ("crop_area", "1 1 2 2")], &grey_u16(4, 3, value2));
        assert_eq!((r.name.as_str(), r.get("decoder")), ("ok", Some("rawler08")), "{:?}", r.get("message"));
        let d = h.ask("develop", &[("id", "7"), ("handle", &handle), ("keep_highlights", "yes")], &[]);
        assert!(is_window_at(&three_floats(&d.payload), 2, 2, 1, 1, value2), "rawler08 after replace: not the new crop");
        let c = h.ask("camera", &[("id", "8"), ("source", "bytes"), ("decoder", "rawler08")], &dng);
        assert_eq!((c.name.as_str(), c.get("decoder"), c.get("photometric")), ("ok", Some("rawler08"), Some("linear")));
    }
    #[cfg(feature = "rawloader")]
    {
        // rawloader reads sensor data and camera data; it does not develop.
        let open = h.ask("open", &[("id", "20"), ("source", "bytes"), ("decoder", "rawloader")], &dng);
        assert_eq!((open.name.as_str(), open.get("decoder")), ("ok", Some("rawloader")), "{:?}", open.get("message"));
        assert_eq!((open.get("photometric"), open.get("cpp"), open.get("width"), open.get("height")), (Some("linear"), Some("3"), Some("8"), Some("6")));
        let handle = open.get("handle").unwrap().to_string();
        let s = h.ask("sensor", &[("id", "21"), ("handle", &handle)], &[]);
        assert_eq!((s.name.as_str(), s.get("decoder"), s.get("sample")), ("ok", Some("rawloader"), Some("u16")));
        assert_eq!(s.payload, grey_u16(8, 6, LinearDng::value), "rawloader's sensor values");
        for (n, name) in ["develop", "replace"].iter().enumerate() {
            let a = h.ask(name, &[("id", &(22 + n).to_string()), ("handle", &handle), ("width", "8"), ("height", "6"), ("sample", "u16")], &grey_u16(8, 6, value2));
            assert_eq!((a.name.as_str(), a.get("stage")), ("error", Some("request")), "{name} of a rawloader picture");
            assert!(a.get("message").unwrap_or_default().contains("rawloader"), "{name}: {:?}", a.get("message"));
        }
        let p = h.ask("preview", &[("id", "25"), ("source", "bytes"), ("decoder", "rawloader")], &dng);
        assert_eq!((p.name.as_str(), p.get("stage")), ("error", Some("request")), "rawloader has no preview");
        let c = h.ask("camera", &[("id", "26"), ("source", "bytes"), ("decoder", "rawloader")], &dng);
        assert_eq!((c.name.as_str(), c.get("decoder"), c.get("photometric"), c.get("width"), c.get("height")), ("ok", Some("rawloader"), Some("linear"), Some("8"), Some("6")), "{:?}", c.get("message"));
    }
    let a = h.ask("hello", &[("id", "99")], &[]);
    assert_eq!(a.name, "ok");
}

/// The other decoders on the owner's test sets (not in git; said when
/// missing): every RAW kind that rawler 0.8.0 / rawloader read gives the
/// same sensor size as rawler 0.7.2 and its sensor values (whether they are
/// the same values is printed) - or an error in words, never the end of the
/// helper.
#[test]
fn the_other_decoders_read_the_test_sets() {
    let files = common::raw_files_of_the_test_sets();
    if files.is_empty() {
        println!("SKIPPED (said, not silent): no RAW file of the test sets on this PC");
        return;
    }
    let names: &[&str] = &[
        "rawler08",
        #[cfg(feature = "rawloader")]
        "rawloader",
    ];
    let mut h = start();
    let mut id = 0u64;
    let mut next = || {
        id += 1;
        id.to_string()
    };
    for file in &files {
        let path = file.to_str().unwrap();
        let own = h.ask("open", &[("id", &next()), ("source", "path"), ("path", path)], &[]);
        assert_eq!(own.name, "ok", "{path}");
        let own_sensor = h.ask("sensor", &[("id", &next()), ("handle", own.get("handle").unwrap())], &[]).payload;
        for name in names {
            let other = h.ask("open", &[("id", &next()), ("source", "path"), ("path", path), ("decoder", name)], &[]);
            if other.name != "ok" {
                println!("{path}: {name} refused it: {:?} {:?}", other.get("stage"), other.get("message"));
                continue;
            }
            println!("{path}: {name} {}x{} {:?} crop {:?}; rawler {}x{} crop {:?}", other.get("width").unwrap(), other.get("height").unwrap(), other.get("photometric"), other.get("crop_area"), own.get("width").unwrap(), own.get("height").unwrap(), own.get("crop_area"));
            assert_eq!((other.get("width"), other.get("height"), other.get("cpp")), (own.get("width"), own.get("height"), own.get("cpp")), "{path}: {name} reads another sensor size");
            let handle = other.get("handle").unwrap().to_string();
            let s = h.ask("sensor", &[("id", &next()), ("handle", &handle)], &[]);
            assert_eq!((s.name.as_str(), s.get("decoder")), ("ok", Some(*name)), "{path}: {name}");
            println!("{path}: {name}: sensor values {} those of rawler 0.7.2", if s.payload == own_sensor { "the same as" } else { "OTHER than" });
            assert_eq!(h.ask("close", &[("id", &next()), ("handle", &handle)], &[]).name, "ok");
        }
        assert_eq!(h.ask("close", &[("id", &next()), ("handle", own.get("handle").unwrap())], &[]).name, "ok");
    }
    assert_eq!(h.ask("hello", &[("id", &next())], &[]).name, "ok", "the helper still answers");
}
