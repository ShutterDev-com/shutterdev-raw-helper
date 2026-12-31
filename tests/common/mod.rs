// shutterdev-raw-helper - reads camera RAW files for other programs.
// Copyright (C) 2026 ShutterDev
//
// This program is free software; you can redistribute it and/or modify it
// under the terms of the GNU Lesser General Public License as published by
// the Free Software Foundation, version 2.1 only. See the file LICENSE.

// Shared by the test files of row H44: a helper started as a program and
// asked through its pipes (as `talk.rs` does), and a made-up linear DNG
// written byte by byte, so the tests need no photo file (Memora HDR R5).

#![allow(dead_code)]

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

pub struct Helper {
    pub child: Child,
    pub input: Option<ChildStdin>,
    pub output: ChildStdout,
}

pub struct Answer {
    pub name: String,
    pub fields: Vec<(String, String)>,
    pub payload: Vec<u8>,
}

impl Answer {
    pub fn get(&self, k: &str) -> Option<&str> {
        self.fields.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str())
    }
}

/// This build of the helper.
pub fn own_exe() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_shutterdev-raw-helper"))
}

pub fn start() -> Helper {
    start_exe(&own_exe(), &[])
}

pub fn start_exe(exe: &Path, args: &[&str]) -> Helper {
    let mut child = Command::new(exe).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("the helper starts");
    let input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    Helper { child, input: Some(input), output }
}

impl Helper {
    pub fn send(&mut self, name: &str, fields: &[(&str, &str)], payload: &[u8]) {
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

    pub fn receive(&mut self) -> Answer {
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

    pub fn ask(&mut self, name: &str, fields: &[(&str, &str)], payload: &[u8]) -> Answer {
        self.send(name, fields, payload);
        self.receive()
    }

    /// Waits (at most 10 s) for the helper to end; its exit code.
    pub fn ended(&mut self) -> Option<i32> {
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

impl Drop for Helper {
    fn drop(&mut self) {
        drop(self.input.take());
        if self.ended().is_none() {
            let _ = self.child.kill();
        }
    }
}

/// The folder of the owner's test sets (not in git), beside this project.
pub fn test_sets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("the Memora HDR folder").join("test-sets")
}

/// One RAW file of each folder of the owner's test sets that holds RAW
/// files, first by name (as `talk.rs` picks them).
pub fn raw_files_of_the_test_sets() -> Vec<PathBuf> {
    raw_files(false)
}

/// Every RAW file of the owner's test sets.
pub fn all_raw_files_of_the_test_sets() -> Vec<PathBuf> {
    raw_files(true)
}

fn raw_files(all: bool) -> Vec<PathBuf> {
    const RAW: [&str; 12] = ["dng", "arw", "cr2", "cr3", "nef", "orf", "raf", "rw2", "pef", "srw", "erf", "iiq"];
    let mut todo = vec![test_sets()];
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
        if all {
            found.extend(files);
        } else {
            found.extend(files.into_iter().next());
        }
    }
    found.sort();
    found
}

// ------------------------------------------------- a made-up linear DNG

/// The made-up linear DNG: its size, its areas and the value of each pixel.
pub struct LinearDng {
    pub width: u32,
    pub height: u32,
    /// ActiveArea as the DNG writes it: top, left, bottom, right.
    pub active: Option<[u32; 4]>,
    /// DefaultCropOrigin (x, y), counted from the active area's corner.
    pub crop_origin: [u32; 2],
    /// DefaultCropSize (width, height).
    pub crop_size: [u32; 2],
}

impl LinearDng {
    /// The standard one of the tests: 8 x 6 pixels, active area from
    /// (left 2, top 1), default crop 4 x 3 at (1, 1) inside it - so the crop
    /// starts at (3, 2) of the whole picture.
    pub fn standard() -> LinearDng {
        LinearDng { width: 8, height: 6, active: Some([1, 2, 6, 8]), crop_origin: [1, 1], crop_size: [4, 3] }
    }

    /// The made-up grey value of pixel (x, y): different everywhere, so a
    /// picture shows which part of the whole it is.
    pub fn value(x: u32, y: u32) -> u16 {
        (100 * (1 + x + 10 * y)) as u16
    }

    /// The crop's corner in the whole picture.
    pub fn crop_corner(&self) -> (u32, u32) {
        let (left, top) = self.active.map(|a| (a[1], a[0])).unwrap_or((0, 0));
        (left + self.crop_origin[0], top + self.crop_origin[1])
    }

    /// The file's bytes: a little-endian TIFF with one IFD that is the
    /// full-size picture itself (uncompressed, 16 bits, three values per
    /// pixel, photometric LinearRaw), grey pixels of [`LinearDng::value`].
    pub fn bytes(&self) -> Vec<u8> {
        let (w, h) = (self.width, self.height);
        let mut pixels = Vec::with_capacity((w * h * 6) as usize);
        for y in 0..h {
            for x in 0..w {
                for _ in 0..3 {
                    pixels.extend_from_slice(&Self::value(x, y).to_le_bytes());
                }
            }
        }
        // Tag, type and value bytes (types: 1 BYTE, 2 ASCII, 3 SHORT,
        // 4 LONG, 5 RATIONAL, 10 SRATIONAL); the count follows from them.
        let short = |v: &[u16]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        let long = |v: &[u32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        let ascii = |s: &str| {
            let mut b = s.as_bytes().to_vec();
            b.push(0);
            b
        };
        let srational = |v: &[(i32, i32)]| v.iter().flat_map(|(n, d)| n.to_le_bytes().into_iter().chain(d.to_le_bytes())).collect::<Vec<u8>>();
        let rational = |v: &[(u32, u32)]| v.iter().flat_map(|(n, d)| n.to_le_bytes().into_iter().chain(d.to_le_bytes())).collect::<Vec<u8>>();
        let mut tags: Vec<(u16, u16, Vec<u8>)> = vec![
            (254, 4, long(&[0])),
            (256, 4, long(&[w])),
            (257, 4, long(&[h])),
            (258, 3, short(&[16, 16, 16])),
            (259, 3, short(&[1])),
            (262, 3, short(&[34892])),
            (271, 2, ascii("ShutterDev")),
            (272, 2, ascii("Made-up Linear")),
            (273, 4, long(&[0])), // filled in below
            (274, 3, short(&[1])),
            (277, 3, short(&[3])),
            (278, 4, long(&[h])),
            (279, 4, long(&[w * h * 6])),
            (284, 3, short(&[1])),
            (36868, 2, ascii("2026:12:30 10:11:12")),
            (50706, 1, vec![1, 4, 0, 0]),
            (50708, 2, ascii("ShutterDev Made-up Linear")),
            (50714, 3, short(&[0, 0, 0])),
            (50717, 3, short(&[65535, 65535, 65535])),
            (50719, 4, long(&self.crop_origin)),
            (50720, 4, long(&self.crop_size)),
            (50721, 10, srational(&[(1, 1), (0, 1), (0, 1), (0, 1), (1, 1), (0, 1), (0, 1), (0, 1), (1, 1)])),
            (50728, 5, rational(&[(1, 1), (1, 1), (1, 1)])),
            (50778, 3, short(&[21])),
        ];
        if let Some(a) = self.active {
            tags.push((50829, 4, long(&a)));
        }
        tags.sort_by_key(|t| t.0);
        let size_of = |typ: u16| match typ {
            3 => 2,
            4 => 4,
            5 | 10 => 8,
            _ => 1,
        };
        let ifd_at = 8u32;
        let ifd_len = 2 + 12 * tags.len() as u32 + 4;
        // Values longer than 4 bytes follow the IFD, then the pixels.
        let padded = |n: usize| (n as u32 + 1) & !1;
        let extra_len: u32 = tags.iter().filter(|t| t.2.len() > 4).map(|t| padded(t.2.len())).sum();
        let pixels_at = ifd_at + ifd_len + extra_len;
        for t in tags.iter_mut() {
            if t.0 == 273 {
                t.2 = long(&[pixels_at]);
            }
        }
        let mut out = b"II*\0".to_vec();
        out.extend_from_slice(&ifd_at.to_le_bytes());
        out.extend_from_slice(&(tags.len() as u16).to_le_bytes());
        let mut extra_at = ifd_at + ifd_len;
        let mut extra = Vec::new();
        for (tag, typ, value) in &tags {
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&typ.to_le_bytes());
            out.extend_from_slice(&((value.len() / size_of(*typ)) as u32).to_le_bytes());
            if value.len() <= 4 {
                let mut v = value.clone();
                v.resize(4, 0);
                out.extend_from_slice(&v);
            } else {
                out.extend_from_slice(&extra_at.to_le_bytes());
                extra.extend_from_slice(value);
                if value.len() % 2 == 1 {
                    extra.push(0);
                }
                extra_at += padded(value.len());
            }
        }
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&extra);
        assert_eq!(out.len() as u32, pixels_at);
        out.extend_from_slice(&pixels);
        out
    }
}

// ------------------------------------- a made-up colour-filter DNG (H47)

/// Memora HDR row H47: a made-up DNG of a colour-filter sensor, written
/// byte by byte like [`LinearDng`]: one uncompressed IFD, 16 bits, one value
/// per pixel, photometric CFA (32803), the pattern `pattern` (one letter per
/// place, R, G or B, row by row) of `pattern_size` places, so a test can
/// make a 2 x 2 (Bayer) and a 6 x 6 (X-Trans) picture.
pub struct CfaDng {
    pub width: u32,
    pub height: u32,
    pub pattern: &'static str,
    pub pattern_size: (u16, u16),
}

impl CfaDng {
    /// A Bayer sensor, 24 x 18.
    pub fn bayer() -> CfaDng {
        CfaDng { width: 24, height: 18, pattern: "RGGB", pattern_size: (2, 2) }
    }

    /// An X-Trans sensor (Fujifilm's 6 x 6 pattern), 24 x 18.
    pub fn xtrans() -> CfaDng {
        CfaDng { width: 24, height: 18, pattern: "GGRGGBGGBGGRBRGRBGGGBGGRGGRGGBRBGBRG", pattern_size: (6, 6) }
    }

    /// The made-up value of pixel (x, y): a soft slope, the same for all
    /// colours (a grey scene).
    pub fn value(x: u32, y: u32) -> u16 {
        (2000 + 300 * x + 200 * y) as u16
    }

    pub fn bytes(&self) -> Vec<u8> {
        let (w, h) = (self.width, self.height);
        let mut pixels = Vec::with_capacity((w * h * 2) as usize);
        for y in 0..h {
            for x in 0..w {
                pixels.extend_from_slice(&Self::value(x, y).to_le_bytes());
            }
        }
        let colours: Vec<u8> = self.pattern.bytes().map(|c| match c {
            b'R' => 0,
            b'G' => 1,
            _ => 2,
        }).collect();
        assert_eq!(colours.len(), usize::from(self.pattern_size.0) * usize::from(self.pattern_size.1), "a pattern of another size");
        let tags: Vec<(u16, u16, Vec<u8>)> = vec![
            (254, 4, long(&[0])),
            (256, 4, long(&[w])),
            (257, 4, long(&[h])),
            (258, 3, short(&[16])),
            (259, 3, short(&[1])),
            (262, 3, short(&[32803])),
            (271, 2, ascii("ShutterDev")),
            (272, 2, ascii("Made-up CFA")),
            (273, 4, long(&[0])),
            (274, 3, short(&[1])),
            (277, 3, short(&[1])),
            (278, 4, long(&[h])),
            (279, 4, long(&[w * h * 2])),
            (284, 3, short(&[1])),
            (33421, 3, short(&[self.pattern_size.0, self.pattern_size.1])),
            (33422, 1, colours),
            (36868, 2, ascii("2026:12:30 10:11:12")),
            (50706, 1, vec![1, 4, 0, 0]),
            (50708, 2, ascii("ShutterDev Made-up CFA")),
            (50710, 1, vec![0, 1, 2]),
            (50711, 3, short(&[1])),
            (50714, 3, short(&[0])),
            (50717, 4, long(&[65535])),
            (50721, 10, srational(&[(1, 1), (0, 1), (0, 1), (0, 1), (1, 1), (0, 1), (0, 1), (0, 1), (1, 1)])),
            (50728, 5, rational(&[(1, 1), (1, 1), (1, 1)])),
            (50778, 3, short(&[21])),
        ];
        tiff(tags, &pixels)
    }
}

fn short(v: &[u16]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn long(v: &[u32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn ascii(s: &str) -> Vec<u8> {
    let mut b = s.as_bytes().to_vec();
    b.push(0);
    b
}

fn srational(v: &[(i32, i32)]) -> Vec<u8> {
    v.iter().flat_map(|(n, d)| n.to_le_bytes().into_iter().chain(d.to_le_bytes())).collect()
}

fn rational(v: &[(u32, u32)]) -> Vec<u8> {
    v.iter().flat_map(|(n, d)| n.to_le_bytes().into_iter().chain(d.to_le_bytes())).collect()
}

/// A little-endian TIFF of one IFD with `tags` (tag, type, value bytes; the
/// strip offset 273 is filled in) and the pixels behind it.
fn tiff(mut tags: Vec<(u16, u16, Vec<u8>)>, pixels: &[u8]) -> Vec<u8> {
    tags.sort_by_key(|t| t.0);
    let size_of = |typ: u16| match typ {
        3 => 2,
        4 => 4,
        5 | 10 => 8,
        _ => 1,
    };
    let ifd_at = 8u32;
    let ifd_len = 2 + 12 * tags.len() as u32 + 4;
    let padded = |n: usize| (n as u32 + 1) & !1;
    let extra_len: u32 = tags.iter().filter(|t| t.2.len() > 4).map(|t| padded(t.2.len())).sum();
    let pixels_at = ifd_at + ifd_len + extra_len;
    for t in tags.iter_mut() {
        if t.0 == 273 {
            t.2 = long(&[pixels_at]);
        }
    }
    let mut out = b"II*\0".to_vec();
    out.extend_from_slice(&ifd_at.to_le_bytes());
    out.extend_from_slice(&(tags.len() as u16).to_le_bytes());
    let mut extra_at = ifd_at + ifd_len;
    let mut extra = Vec::new();
    for (tag, typ, value) in &tags {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&typ.to_le_bytes());
        out.extend_from_slice(&((value.len() / size_of(*typ)) as u32).to_le_bytes());
        if value.len() <= 4 {
            let mut v = value.clone();
            v.resize(4, 0);
            out.extend_from_slice(&v);
        } else {
            out.extend_from_slice(&extra_at.to_le_bytes());
            extra.extend_from_slice(value);
            if value.len() % 2 == 1 {
                extra.push(0);
            }
            extra_at += padded(value.len());
        }
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&extra);
    assert_eq!(out.len() as u32, pixels_at);
    out.extend_from_slice(pixels);
    out
}

/// A `develop` payload (`kind=three`) as pixels of three 32-bit floats.
pub fn three_floats(payload: &[u8]) -> Vec<[f32; 3]> {
    payload.chunks_exact(12).map(|c| [0, 1, 2].map(|k| f32::from_le_bytes([c[4 * k], c[4 * k + 1], c[4 * k + 2], c[4 * k + 3]]))).collect()
}

/// `true` when the developed picture (`width` x `height`, grey input) is
/// the window of the made-up picture whose corner is `(x0, y0)`, judged by
/// the green value of every pixel against the first one (white balance and
/// colour matrix are linear, so the ratios of grey pixels stay).
pub fn is_window_at(pixels: &[[f32; 3]], width: usize, height: usize, x0: u32, y0: u32, value: impl Fn(u32, u32) -> u16) -> bool {
    if pixels.len() != width * height || pixels.is_empty() || pixels[0][1] <= 0.0 {
        return false;
    }
    let first = pixels[0][1] as f64;
    let base = value(x0, y0) as f64;
    (0..height).all(|j| {
        (0..width).all(|i| {
            let got = pixels[j * width + i][1] as f64 / first;
            let want = value(x0 + i as u32, y0 + j as u32) as f64 / base;
            (got - want).abs() <= 1e-4 * want.max(1.0)
        })
    })
}
