// shutterdev-raw-helper - reads camera RAW files for other programs.
// Copyright (C) 2026 ShutterDev
//
// This program is free software; you can redistribute it and/or modify it
// under the terms of the GNU Lesser General Public License as published by
// the Free Software Foundation, version 2.1 only. See the file LICENSE.

//! Memora HDR row H41b (point 5, LICENCE_REVIEW.md point 16): NOTICE.txt
//! holds every copyright notice of rawler's source as it stands there (names
//! with letters outside ASCII written in plain letters), and the MIT
//! permission notice of its MIT parts. rawler's source is read where cargo
//! keeps it: the folder `vendor` of a source ZIP, else cargo's registry.
//!
//! Row H47: TWO KINDS of the helper, each with a notice that names only
//! what is inside: NOTICE.txt (rawler 0.7.2 and 0.8.0, the helper of Memora
//! HDR and the other programs) and NOTICE-WITH-RAWLOADER.txt (the kind built
//! with the build option `rawloader`: also rawloader 0.37.1, whose files
//! carry no copyright lines; its author and licence are named).

use std::path::{Path, PathBuf};

/// The source folder of a package of Cargo.lock (`name-version`), if cargo
/// has it on this PC.
fn package_source(folder: &str) -> Option<PathBuf> {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let vendored = here.join("vendor").join(folder);
    if vendored.is_dir() {
        return Some(vendored);
    }
    let home = std::env::var_os("CARGO_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_default()).join(".cargo"));
    let registry = home.join("registry").join("src");
    std::fs::read_dir(&registry).ok()?.flatten().map(|e| e.path().join(folder)).find(|p| p.is_dir())
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Plain letters for the few names that have others.
fn plain(text: &str) -> String {
    text.replace('\u{f4}', "o").replace('\u{fc}', "ue").replace('\u{e9}', "e").replace('\u{f6}', "oe").replace('\u{e4}', "ae")
}

/// The copyright notices in the comments of a package's source files.
fn notices(source: &Path) -> Vec<String> {
    let mut files = Vec::new();
    rust_files(&source.join("src"), &mut files);
    let mut found: Vec<String> = Vec::new();
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        for line in text.lines() {
            let t = line.trim();
            if !t.starts_with("//") {
                continue;
            }
            let t = t.trim_start_matches('/').trim();
            let is_notice = t.strip_prefix("Copyright ").is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()) || r.starts_with("(C) "))
                || t.strip_prefix("(c) ").is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
            if is_notice {
                let n = plain(t);
                if !found.contains(&n) {
                    found.push(n);
                }
            }
        }
    }
    found
}

/// The notice of one kind: NOTICE.txt, or NOTICE-WITH-RAWLOADER.txt.
fn notice_file(name: &str) -> String {
    let notice = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(notice.is_ascii(), "{name} is not plain ASCII");
    notice
}

fn notice_txt() -> String {
    notice_file("NOTICE.txt")
}

/// The notices of `folder` (a package's source) that `notice` lacks.
fn missing_in(notice: &str, folder: &str, at_least: usize) -> Vec<String> {
    let source = package_source(folder).unwrap_or_else(|| panic!("the source of {folder} is neither in vendor nor in cargo's registry"));
    let all = notices(&source);
    assert!(all.len() >= at_least, "only {} notices found in {folder}: {all:?}", all.len());
    all.into_iter().filter(|n| !notice.contains(n.as_str())).collect()
}

/// Both notices hold every notice of both rawlers (rawler 0.8.0 is always
/// inside since row H47, so its source is always here) and the MIT
/// permission notice.
#[test]
fn notice_txt_holds_every_copyright_notice_of_rawler() {
    for name in ["NOTICE.txt", "NOTICE-WITH-RAWLOADER.txt"] {
        let notice = notice_file(name);
        for folder in ["rawler-0.7.2", "rawler-0.8.0"] {
            let missing = missing_in(&notice, folder, 15);
            assert!(missing.is_empty(), "{name} lacks these notices of {folder}: {missing:#?}");
        }
        // The MIT parts (ljpeg92.rs, formats/bmff, formats/tiff, tags.rs) need their permission notice.
        assert!(notice.contains("The above copyright notice and this permission notice shall be included in"), "{name}: the MIT permission notice is missing");
        assert!(notice.contains("Daniel Vogelbacher <daniel@chaospixel.com>") && notice.contains("Pedro Corte-Real <pedro@pedrocr.net>"), "{name}: rawler's authors are missing");
        assert!(notice.contains("0.7.2") && notice.contains("0.8.0"), "{name} does not name both rawlers");
    }
}

/// Row H47: each kind's notice names only what is inside it.
#[test]
fn each_kind_s_notice_names_only_what_is_inside() {
    let standard = notice_txt();
    for never in ["rawloader 0.37.1", "https://github.com/pedrocr/rawloader"] {
        assert!(!standard.contains(never), "NOTICE.txt (the helper without rawloader) names '{never}'");
    }
    let other = notice_file("NOTICE-WITH-RAWLOADER.txt");
    for must in ["rawloader 0.37.1", "https://github.com/pedrocr/rawloader", "build option", "with-rawloader-source.zip"] {
        assert!(other.contains(must), "NOTICE-WITH-RAWLOADER.txt does not name '{must}'");
    }
    if cfg!(feature = "rawloader") || package_source("rawloader-0.37.1").is_some() {
        let missing = missing_in(&other, "rawloader-0.37.1", 0);
        assert!(missing.is_empty(), "NOTICE-WITH-RAWLOADER.txt lacks these notices of rawloader: {missing:#?}");
    }
}
