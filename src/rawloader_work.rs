// shutterdev-raw-helper - reads camera RAW files for other programs.
// Copyright (C) 2026 ShutterDev
//
// This program is free software; you can redistribute it and/or modify it
// under the terms of the GNU Lesser General Public License as published by
// the Free Software Foundation, version 2.1 only. See the file LICENSE.

//! The build option `rawloader` (Memora HDR row H44): rawloader 0.37.1 as a
//! decoder by name (`decoder=rawloader`), for `open`, `sensor` and `camera`.
//! rawloader only reads: it has no develop and no stored preview, and
//! `replace` is not offered for its pictures. Its values are given in the
//! keys of INTERFACE.md part 4 with the same meaning as rawler's:
//!
//! - `black_levels` / `black_pattern`: rawloader keeps one black level per
//!   colour; they are laid out as a pattern of the colour-filter pattern's
//!   size (each place gets the black of its colour), or one per value for a
//!   picture of three or four values per pixel;
//! - `crop_area`: rawloader's crops (the borders to cut off);
//! - `bits`, `active_area` and `color_matrix.*`: rawloader does not know
//!   them, the keys are missing.

use std::io::Cursor;

use crate::work::{field, floats, read_source, Answer, Bytes, Failure, Source};

/// The picture type of rawloader.
pub type Picture = rawloader::RawImage;

/// rawloader names no kind of error; it says "Couldn't find" when it knows
/// no decoder or camera for the file.
fn failure(e: rawloader::RawLoaderError) -> Failure {
    let text = e.to_string();
    let stage = if text.contains("Couldn't find") { "decoder" } else { "read" };
    Failure::new(stage, text)
}

fn photometric(raw: &Picture) -> &'static str {
    if raw.cpp == 1 && raw.cfa.is_valid() {
        "cfa"
    } else if raw.cpp == 1 {
        "black_is_zero"
    } else {
        "linear"
    }
}

/// The crop as left, top, width, height; `None` when there is none.
fn crop_area(raw: &Picture) -> Option<String> {
    let [top, right, bottom, left] = raw.crops;
    if raw.crops == [0; 4] || left + right >= raw.width || top + bottom >= raw.height {
        return None;
    }
    Some(format!("{left} {top} {} {}", raw.width - left - right, raw.height - top - bottom))
}

/// rawloader's black levels as a pattern of places (INTERFACE.md "open").
fn black_pattern(raw: &Picture) -> (Vec<u16>, [usize; 3]) {
    if raw.cpp == 1 && raw.cfa.is_valid() {
        let (w, h) = (raw.cfa.width.max(1), raw.cfa.height.max(1));
        let levels = (0..h).flat_map(|row| (0..w).map(move |col| (row, col))).map(|(row, col)| raw.blacklevels[raw.cfa.color_at(row, col).min(3)]).collect();
        (levels, [w, h, 1])
    } else {
        let cpp = raw.cpp.clamp(1, 4);
        (raw.blacklevels[..cpp].to_vec(), [1, 1, cpp])
    }
}

/// The sensor data of a rawloader picture (INTERFACE.md "open").
pub fn sensor_fields(raw: &Picture) -> Vec<(String, String)> {
    let mut f = vec![
        field("make", &raw.make),
        field("model", &raw.model),
        field("clean_make", &raw.clean_make),
        field("clean_model", &raw.clean_model),
        field("width", raw.width),
        field("height", raw.height),
        field("cpp", raw.cpp),
        field("photometric", photometric(raw)),
    ];
    if photometric(raw) == "cfa" {
        f.push(field("cfa", &raw.cfa.name));
        f.push(field("cfa_size", format!("{} {}", raw.cfa.width, raw.cfa.height)));
    }
    f.push(field("data", if matches!(raw.data, rawloader::RawImageData::Float(_)) { "float" } else { "integer" }));
    let whites = &raw.whitelevels[..raw.cpp.clamp(1, 4)];
    f.push(field("white_levels", whites.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" ")));
    let (blacks, p) = black_pattern(raw);
    f.push(field("black_levels", blacks.iter().map(|b| format!("{b}/1")).collect::<Vec<_>>().join(" ")));
    f.push(field("black_pattern", format!("{} {} {}", p[0], p[1], p[2])));
    f.push(field("wb_as_shot", floats(&raw.wb_coeffs)));
    f.push(field("xyz_to_cam", floats(&raw.xyz_to_cam.concat())));
    if let Some(c) = crop_area(raw) {
        f.push(field("crop_area", c));
    }
    f.push(field("orientation", raw.orientation.to_u16()));
    f
}

/// `open` through rawloader.
pub fn open(source: Source) -> Result<(Picture, Vec<(String, String)>), Failure> {
    let bytes = read_source(source)?;
    let raw = rawloader::decode(&mut Cursor::new(&bytes)).map_err(failure)?;
    let fields = sensor_fields(&raw);
    Ok((raw, fields))
}

/// `sensor` of a rawloader picture.
pub fn sensor(raw: &Picture) -> Answer {
    let (kind, payload) = match &raw.data {
        rawloader::RawImageData::Integer(v) => ("u16", Bytes::U16(v.clone())),
        rawloader::RawImageData::Float(v) => ("f32", Bytes::F32(v.clone())),
    };
    Answer { fields: vec![field("width", raw.width), field("height", raw.height), field("cpp", raw.cpp), field("sample", kind)], payload }
}

/// `camera` through rawloader: what its picture "as a dummy" (no pixels)
/// knows - make, model, size, crop, orientation, photometric. rawloader
/// reads no exposure data.
pub fn camera(source: Source) -> Result<Answer, Failure> {
    let bytes = read_source(source)?;
    let raw = rawloader::decode_dummy(&mut Cursor::new(&bytes)).map_err(failure)?;
    let mut f = vec![field("make", &raw.make), field("model", &raw.model), field("orientation", raw.orientation.to_u16())];
    if raw.width > 0 && raw.height > 0 {
        f.push(field("width", raw.width));
        f.push(field("height", raw.height));
        if let Some(c) = crop_area(&raw) {
            f.push(field("crop_area", c));
        }
    }
    f.push(field("photometric", photometric(&raw)));
    Ok(Answer { fields: f, payload: Bytes::Owned(Vec::new()) })
}
