// shutterdev-raw-helper - reads camera RAW files for other programs.
// Copyright (C) 2026 ShutterDev
//
// This program is free software; you can redistribute it and/or modify it
// under the terms of the GNU Lesser General Public License as published by
// the Free Software Foundation, version 2.1 only. See the file LICENSE.

//! Memora HDR row H47: rawler 0.8.0 is always inside, and the helper chooses
//! it BY ITSELF for a picture whose colour pattern is not 2 x 2 (X-Trans:
//! rawler 0.7.2 develops those about twice too green) and for a file rawler
//! 0.7.2 does not know at all - when the request names no decoder. The
//! answer names the decoder that worked; a request that names a decoder gets
//! that one. A 2 x 2 picture stays with rawler 0.7.2.
//!
//! The choice is guarded by made-up DNGs written by the test itself (a 6 x 6
//! and a 2 x 2 pattern); the owner's sample files are used only where said.

mod common;

use std::path::PathBuf;

use common::{start, CfaDng};

#[test]
fn hello_names_both_rawlers() {
    let mut h = start();
    let a = h.ask("hello", &[("id", "1")], &[]);
    assert_eq!(a.name, "ok");
    let decoders = a.get("decoders").unwrap_or_default();
    assert!(decoders.starts_with("rawler 0.7.2, rawler08 0.8.0"), "rawler 0.8.0 is not always inside: {decoders:?}");
    assert_eq!(decoders.contains("rawloader"), cfg!(feature = "rawloader"), "{decoders:?}");
}

#[test]
fn a_6_by_6_picture_is_opened_and_developed_by_rawler_0_8_0_by_itself() {
    let dng = CfaDng::xtrans().bytes();
    let mut h = start();
    let open = h.ask("open", &[("id", "1"), ("source", "bytes")], &dng);
    assert_eq!(open.name, "ok", "{:?}", open.get("message"));
    assert_eq!((open.get("photometric"), open.get("cfa_size")), (Some("cfa"), Some("6 6")));
    assert_eq!(open.get("decoder"), Some("rawler08"), "a 6 x 6 picture asked without a decoder was not opened by rawler 0.8.0");
    let handle = open.get("handle").unwrap().to_string();
    let s = h.ask("sensor", &[("id", "2"), ("handle", &handle)], &[]);
    assert_eq!((s.name.as_str(), s.get("decoder")), ("ok", Some("rawler08")));
    let d = h.ask("develop", &[("id", "3"), ("handle", &handle), ("keep_highlights", "yes"), ("close", "yes")], &[]);
    assert_eq!((d.name.as_str(), d.get("decoder"), d.get("kind")), ("ok", Some("rawler08"), Some("three")), "{:?}", d.get("message"));
    // The same through a path (as Memora HDR asks).
    let file = scratch("xtrans.dng", &dng);
    let open = h.ask("open", &[("id", "4"), ("source", "path"), ("path", file.to_str().unwrap())], &[]);
    assert_eq!((open.name.as_str(), open.get("decoder")), ("ok", Some("rawler08")), "{:?}", open.get("message"));
    assert_eq!(h.ask("close", &[("id", "5"), ("handle", open.get("handle").unwrap())], &[]).name, "ok");
}

#[test]
fn a_2_by_2_picture_stays_with_rawler_0_7_2() {
    let dng = CfaDng::bayer().bytes();
    let mut h = start();
    let open = h.ask("open", &[("id", "1"), ("source", "bytes")], &dng);
    assert_eq!(open.name, "ok", "{:?}", open.get("message"));
    assert_eq!((open.get("cfa_size"), open.get("decoder")), (Some("2 2"), Some("rawler")), "a 2 x 2 picture left rawler 0.7.2");
    let d = h.ask("develop", &[("id", "2"), ("handle", open.get("handle").unwrap()), ("keep_highlights", "yes"), ("close", "yes")], &[]);
    assert_eq!((d.name.as_str(), d.get("decoder")), ("ok", Some("rawler")), "{:?}", d.get("message"));
    for (id, name) in [("3", "camera"), ("4", "preview")] {
        let a = h.ask(name, &[("id", id), ("source", "bytes")], &dng);
        assert_eq!(a.get("decoder"), Some("rawler"), "{name} of a 2 x 2 picture: {:?}", a.get("message"));
    }
}

#[test]
fn a_request_that_names_a_decoder_gets_that_one() {
    let dng = CfaDng::xtrans().bytes();
    let mut h = start();
    for (id, name) in [("1", "rawler"), ("3", "rawler08")] {
        let open = h.ask("open", &[("id", id), ("source", "bytes"), ("decoder", name)], &dng);
        assert_eq!((open.name.as_str(), open.get("decoder"), open.get("cfa_size")), ("ok", Some(name), Some("6 6")), "decoder={name}: {:?}", open.get("message"));
        assert_eq!(h.ask("close", &[("id", "2"), ("handle", open.get("handle").unwrap())], &[]).name, "ok");
    }
    // The camera data of a 6 x 6 picture stays rawler 0.7.2's (only its
    // colours are 0.7.2's fault).
    let c = h.ask("camera", &[("id", "4"), ("source", "bytes")], &dng);
    assert_eq!((c.name.as_str(), c.get("decoder")), ("ok", Some("rawler")), "{:?}", c.get("message"));
}

#[test]
fn a_file_no_rawler_knows_is_refused_by_rawler_0_7_2_as_before() {
    let mut h = start();
    let a = h.ask("open", &[("id", "1"), ("source", "bytes")], b"II*\0this is no RAW file");
    assert_eq!((a.name.as_str(), a.get("decoder")), ("error", Some("rawler")), "{:?}", a.get("message"));
    let a = h.ask("camera", &[("id", "2"), ("source", "bytes")], b"nothing at all");
    assert_eq!((a.name.as_str(), a.get("decoder")), ("error", Some("rawler")), "{:?}", a.get("message"));
}

/// The owner's sample of a camera rawler 0.7.2 does not know (OM System
/// OM-5 Mark II, `.ORI`) - not in git; said when missing.
#[test]
fn a_file_rawler_0_7_2_does_not_know_is_read_by_rawler_0_8_0() {
    let file = samples().join("OM_System_OM-5_2_hires_b.ORI");
    if !file.is_file() {
        println!("SKIPPED (said, not silent): {} is not on this PC", file.display());
        return;
    }
    let path = file.to_str().unwrap();
    let mut h = start();
    let own = h.ask("open", &[("id", "1"), ("source", "path"), ("path", path), ("decoder", "rawler")], &[]);
    assert_eq!((own.name.as_str(), own.get("stage")), ("error", Some("decoder")), "rawler 0.7.2 knows this camera now - choose another sample");
    let open = h.ask("open", &[("id", "2"), ("source", "path"), ("path", path)], &[]);
    assert_eq!((open.name.as_str(), open.get("decoder")), ("ok", Some("rawler08")), "{:?}", open.get("message"));
    let d = h.ask("develop", &[("id", "3"), ("handle", open.get("handle").unwrap()), ("keep_highlights", "yes"), ("close", "yes")], &[]);
    assert_eq!((d.name.as_str(), d.get("decoder")), ("ok", Some("rawler08")), "{:?}", d.get("message"));
    for (id, name) in [("4", "camera"), ("5", "preview")] {
        let a = h.ask(name, &[("id", id), ("source", "path"), ("path", path)], &[]);
        assert_eq!((a.name.as_str(), a.get("decoder")), ("ok", Some("rawler08")), "{name}: {:?}", a.get("message"));
    }
}

/// The folder `RAW_Samples` beside the projects on the owner's PC, found
/// from this folder (three folders up), never from a drive letter.
fn samples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3).expect("the folder above the projects").join("RAW_Samples")
}

/// A file in the test's own scratch folder (Cargo's target\tmp).
fn scratch(name: &str, bytes: &[u8]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("h47");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(name);
    std::fs::write(&file, bytes).unwrap();
    file
}
