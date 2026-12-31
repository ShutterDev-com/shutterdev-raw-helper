// shutterdev-raw-helper - reads camera RAW files for other programs.
// Copyright (C) 2026 ShutterDev
//
// This program is free software; you can redistribute it and/or modify it
// under the terms of the GNU Lesser General Public License as published by
// the Free Software Foundation, version 2.1 only. See the file LICENSE.

//! The helper started as a program and asked through its pipes, as an
//! asker does (INTERFACE.md). The frames are written again here from the
//! description (a test is an asker too).

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

struct Helper {
    child: Child,
    input: Option<ChildStdin>,
    output: ChildStdout,
}

struct Answer {
    name: String,
    fields: Vec<(String, String)>,
    payload: Vec<u8>,
}

impl Answer {
    fn get(&self, k: &str) -> Option<&str> {
        self.fields.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str())
    }
}

fn start() -> Helper {
    let mut child = Command::new(env!("CARGO_BIN_EXE_shutterdev-raw-helper")).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("the helper starts");
    let input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    Helper { child, input: Some(input), output }
}

impl Helper {
    fn send(&mut self, name: &str, fields: &[(&str, &str)], payload: &[u8]) {
        let mut head = name.to_string();
        for (k, v) in fields {
            head.push('\n');
            head.push_str(&format!("{k}={v}"));
        }
        let mut frame = b"SRH1".to_vec();
        frame.extend_from_slice(&(head.len() as u32).to_le_bytes());
        frame.extend_from_slice(head.as_bytes());
        frame.extend_from_slice(&(payload.len() as u64).to_le_bytes());
        frame.extend_from_slice(payload);
        let input = self.input.as_mut().expect("input open");
        input.write_all(&frame).unwrap();
        input.flush().unwrap();
    }

    fn receive(&mut self) -> Answer {
        let mut four = [0u8; 4];
        self.output.read_exact(&mut four).expect("an answer");
        assert_eq!(&four, b"SRH1");
        self.output.read_exact(&mut four).unwrap();
        let mut head = vec![0u8; u32::from_le_bytes(four) as usize];
        self.output.read_exact(&mut head).unwrap();
        let mut eight = [0u8; 8];
        self.output.read_exact(&mut eight).unwrap();
        let mut payload = vec![0u8; u64::from_le_bytes(eight) as usize];
        self.output.read_exact(&mut payload).unwrap();
        let head = String::from_utf8(head).unwrap();
        let mut lines = head.split('\n');
        let name = lines.next().unwrap().to_string();
        let fields = lines.map(|l| l.split_once('=').map(|(k, v)| (k.to_string(), v.to_string())).unwrap_or((l.to_string(), String::new()))).collect();
        Answer { name, fields, payload }
    }

    fn ask(&mut self, name: &str, fields: &[(&str, &str)], payload: &[u8]) -> Answer {
        self.send(name, fields, payload);
        self.receive()
    }

    /// Waits (at most 10 s) for the helper to end; its exit code.
    fn ended(&mut self) -> Option<i32> {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(10) {
            if let Ok(Some(status)) = self.child.try_wait() {
                return Some(status.code().unwrap_or(-1));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        None
    }
}

#[test]
fn hello_says_the_interface_the_name_and_the_decoder() {
    let mut h = start();
    let a = h.ask("hello", &[("id", "5")], &[]);
    assert_eq!(a.name, "ok");
    assert_eq!(a.get("id"), Some("5"));
    assert_eq!(a.get("interface"), Some("1"));
    assert_eq!(a.get("helper"), Some("shutterdev-raw-helper"));
    assert_eq!(a.get("version"), Some(env!("CARGO_PKG_VERSION")));
    // Row H47: rawler 0.8.0 always follows the own one; with the build
    // option rawloader too.
    if cfg!(feature = "rawloader") {
        assert!(a.get("decoders").unwrap_or_default().starts_with("rawler 0.7.2, rawler08 0.8.0, "), "{:?}", a.get("decoders"));
    } else {
        assert_eq!(a.get("decoders"), Some("rawler 0.7.2, rawler08 0.8.0"));
    }
    assert!(a.payload.is_empty());
    let end = h.ask("end", &[("id", "6")], &[]);
    assert_eq!((end.name.as_str(), end.get("id")), ("ok", Some("6")));
    assert_eq!(h.ended(), Some(0), "the helper did not end after `end`");
}

#[test]
fn a_broken_file_is_an_answer_in_words_and_the_helper_goes_on() {
    let mut h = start();
    let a = h.ask("open", &[("id", "1"), ("source", "bytes")], b"II*\0this is no RAW file");
    assert_eq!(a.name, "error");
    assert_eq!(a.get("stage"), Some("decoder"));
    assert!(!a.get("message").unwrap_or_default().is_empty());
    let a = h.ask("preview", &[("id", "2"), ("source", "bytes")], b"nothing");
    assert_eq!(a.name, "error");
    let a = h.ask("open", &[("id", "3"), ("source", "path"), ("path", "Z:\\no\\such\\file.dng")], &[]);
    assert_eq!((a.name.as_str(), a.get("stage")), ("error", Some("source")));
    // Still running and answering.
    let a = h.ask("hello", &[("id", "4")], &[]);
    assert_eq!(a.name, "ok");
    drop(h.input.take());
    assert_eq!(h.ended(), Some(0), "the helper did not end when its input ended");
}

#[test]
fn a_wrong_request_is_an_answer_in_words() {
    let mut h = start();
    for (name, fields) in [("paint", vec![("id", "1")]), ("develop", vec![("id", "2")]), ("develop", vec![("id", "3"), ("handle", "99")]), ("close", vec![("id", "4"), ("handle", "1")]), ("release", vec![("id", "5"), ("shm_name", "x")])] {
        let a = h.ask(name, &fields, &[]);
        assert_eq!(a.name, "error", "{name} {fields:?}");
        assert_eq!(a.get("stage"), Some("request"), "{name}");
    }
    let a = h.ask("hello", &[("id", "6")], &[]);
    assert_eq!(a.name, "ok");
}

#[test]
fn a_broken_frame_ends_the_helper_with_one_answer() {
    let mut h = start();
    h.input.as_mut().unwrap().write_all(b"XXXX\0\0\0\0\0\0\0\0\0\0\0\0").unwrap();
    h.input.as_mut().unwrap().flush().unwrap();
    let a = h.receive();
    assert_eq!((a.name.as_str(), a.get("id"), a.get("stage")), ("error", Some("0"), Some("request")));
    assert_eq!(h.ended(), Some(0));
}

/// A real RAW file of the owner's test sets (not in git): the sensor data,
/// the develop through the pipe and through shared memory, the preview.
#[test]
fn a_real_dng_is_opened_developed_and_its_preview_given() {
    let dng = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("test-sets").join("SET03").join("DNG").join("DSC00390.dng");
    if !dng.is_file() {
        println!("SKIPPED (said, not silent): the test set {} is missing on this PC", dng.display());
        return;
    }
    let path = dng.to_str().unwrap();
    let mut h = start();
    let open = h.ask("open", &[("id", "1"), ("source", "path"), ("path", path)], &[]);
    assert_eq!(open.name, "ok", "{:?}", open.get("message"));
    assert_eq!(open.get("photometric"), Some("cfa"));
    assert_eq!(open.get("data"), Some("integer"));
    let handle = open.get("handle").unwrap().to_string();
    let pipe = h.ask("develop", &[("id", "2"), ("handle", &handle), ("keep_highlights", "yes"), ("transfer", "pipe")], &[]);
    assert_eq!((pipe.name.as_str(), pipe.get("kind"), pipe.get("payload")), ("ok", Some("three"), Some("inline")));
    let (w, hh): (usize, usize) = (pipe.get("width").unwrap().parse().unwrap(), pipe.get("height").unwrap().parse().unwrap());
    assert_eq!(pipe.payload.len(), w * hh * 12);
    let shm = h.ask("develop", &[("id", "3"), ("handle", &handle), ("keep_highlights", "yes"), ("transfer", "shm"), ("close", "yes")], &[]);
    if cfg!(windows) {
        assert_eq!((shm.name.as_str(), shm.get("payload")), ("ok", Some("shm")));
        assert_eq!(shm.get("shm_size").unwrap().parse::<usize>().unwrap(), w * hh * 12);
        assert!(shm.payload.is_empty());
        let name = shm.get("shm_name").unwrap().to_string();
        let r = h.ask("release", &[("id", "4"), ("shm_name", &name)], &[]);
        assert_eq!(r.name, "ok");
    }
    // `close=yes` closed the picture.
    let gone = h.ask("close", &[("id", "5"), ("handle", &handle)], &[]);
    assert_eq!(gone.name, "error");
    let preview = h.ask("preview", &[("id", "6"), ("source", "path"), ("path", path)], &[]);
    assert_eq!(preview.name, "ok");
    let (pw, ph): (usize, usize) = (preview.get("width").unwrap().parse().unwrap(), preview.get("height").unwrap().parse().unwrap());
    assert_eq!(preview.get("pixel"), Some("rgb8"));
    assert_eq!(preview.payload.len(), pw * ph * 3);
    let camera = h.ask("camera", &[("id", "7"), ("source", "path"), ("path", path)], &[]);
    assert_eq!(camera.name, "ok");
    assert!(camera.get("make").is_some());
}

/// One RAW file of each folder of the owner's test sets that holds RAW
/// files (not in git; `..\test-sets` beside this folder), first by name.
fn raw_files_of_the_test_sets() -> Vec<PathBuf> {
    const RAW: [&str; 12] = ["dng", "arw", "cr2", "cr3", "nef", "orf", "raf", "rw2", "pef", "srw", "erf", "iiq"];
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("test-sets");
    let mut todo = vec![root];
    let mut found = Vec::new();
    while let Some(dir) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let mut files: Vec<PathBuf> = Vec::new();
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
            } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| RAW.contains(&x.to_ascii_lowercase().as_str())) {
                files.push(p);
            }
        }
        files.sort();
        found.extend(files.into_iter().next());
    }
    found.sort();
    found
}

/// Memora HDR row H41b (point 8a): `camera` gives the sensor's `width` and
/// `height` (the whole sensor) and, where known, `active_area` and
/// `crop_area` - the same keys and the same numbers as `open` - for every
/// RAW kind of the test sets, without decoding the picture. With the size
/// keys taken out of `camera` again, this test goes red.
#[test]
fn camera_gives_the_sizes_of_open_without_decoding() {
    let files = raw_files_of_the_test_sets();
    if files.is_empty() {
        println!("SKIPPED (said, not silent): no RAW file of the test sets on this PC");
        return;
    }
    let mut h = start();
    for (n, file) in files.iter().enumerate() {
        let path = file.to_str().unwrap();
        let id = (10 * n + 1).to_string();
        let started = Instant::now();
        let camera = h.ask("camera", &[("id", &id), ("source", "path"), ("path", path)], &[]);
        let camera_ms = started.elapsed().as_millis();
        assert_eq!(camera.name, "ok", "{path}: {:?}", camera.get("message"));
        let started = Instant::now();
        let open = h.ask("open", &[("id", &(10 * n + 2).to_string()), ("source", "path"), ("path", path)], &[]);
        let open_ms = started.elapsed().as_millis();
        assert_eq!(open.name, "ok", "{path}: {:?}", open.get("message"));
        for key in ["width", "height", "active_area", "crop_area"] {
            assert_eq!(camera.get(key), open.get(key), "{path}: `{key}` of camera differs from open");
        }
        assert!(camera.get("width").is_some() && camera.get("height").is_some(), "{path}: camera gives no size");
        assert!(camera.get("make").is_some() && camera.get("model").is_some(), "{path}: the other camera data are missing");
        println!("{path}: camera {camera_ms} ms, open {open_ms} ms; {}x{}, active {:?}, crop {:?}", camera.get("width").unwrap(), camera.get("height").unwrap(), camera.get("active_area"), camera.get("crop_area"));
        let handle = open.get("handle").unwrap().to_string();
        assert_eq!(h.ask("close", &[("id", &(10 * n + 3).to_string()), ("handle", &handle)], &[]).name, "ok");
    }
}

/// Memora HDR row H41b (point 8b): every answer that comes from a decoder
/// names it (`decoder=rawler`); a request may ask for a decoder by name, and
/// a name the helper does not have is an error of the request - never
/// silently another decoder. Still interface 1.
#[test]
fn answers_name_their_decoder_and_another_decoder_is_refused() {
    let mut h = start();
    let hello = h.ask("hello", &[("id", "1")], &[]);
    assert_eq!(hello.get("interface"), Some("1"));
    assert!(hello.get("decoders").unwrap_or_default().starts_with("rawler 0.7.2"), "{:?}", hello.get("decoders"));
    // A decoder's own error names it.
    let a = h.ask("open", &[("id", "2"), ("source", "bytes")], b"II*\0this is no RAW file");
    assert_eq!((a.name.as_str(), a.get("stage"), a.get("decoder")), ("error", Some("decoder"), Some("rawler")));
    let a = h.ask("camera", &[("id", "3"), ("source", "bytes"), ("decoder", "rawler")], b"nothing");
    assert_eq!((a.name.as_str(), a.get("stage"), a.get("decoder")), ("error", Some("decoder"), Some("rawler")), "decoder=rawler is this helper's own decoder");
    // Another name: refused as a wrong request, for every request that
    // reads with a decoder, before anything is read.
    for (n, name) in ["open", "camera", "preview", "sensor", "develop"].iter().enumerate() {
        let id = (10 + n).to_string();
        let a = h.ask(name, &[("id", &id), ("source", "path"), ("path", "Z:\\no\\such\\file.dng"), ("handle", "1"), ("decoder", "libraw")], &[]);
        assert_eq!((a.name.as_str(), a.get("stage")), ("error", Some("request")), "{name} with decoder=libraw");
        assert!(a.get("message").unwrap_or_default().contains("libraw"), "{name}: {:?}", a.get("message"));
        assert_eq!(a.get("decoder"), None, "{name}: no decoder answered");
    }
    // A real file: its answers name the decoder.
    let dng = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("test-sets").join("SET03").join("DNG").join("DSC00390.dng");
    if !dng.is_file() {
        println!("SKIPPED the real-file part (said, not silent): {} is missing on this PC", dng.display());
        return;
    }
    let path = dng.to_str().unwrap();
    for (n, name) in ["open", "camera", "preview"].iter().enumerate() {
        let a = h.ask(name, &[("id", &(20 + n).to_string()), ("source", "path"), ("path", path)], &[]);
        assert_eq!((a.name.as_str(), a.get("decoder")), ("ok", Some("rawler")), "{name}");
        if *name == "open" {
            let handle = a.get("handle").unwrap().to_string();
            let s = h.ask("sensor", &[("id", "30"), ("handle", &handle)], &[]);
            assert_eq!((s.name.as_str(), s.get("decoder")), ("ok", Some("rawler")), "sensor");
            let d = h.ask("develop", &[("id", "31"), ("handle", &handle), ("close", "yes")], &[]);
            assert_eq!((d.name.as_str(), d.get("decoder")), ("ok", Some("rawler")), "develop");
        }
    }
}
