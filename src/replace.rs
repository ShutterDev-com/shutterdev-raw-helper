// shutterdev-raw-helper - reads camera RAW files for other programs.
// Copyright (C) 2026 ShutterDev
//
// This program is free software; you can redistribute it and/or modify it
// under the terms of the GNU Lesser General Public License as published by
// the Free Software Foundation, version 2.1 only. See the file LICENSE.

//! The request `replace` (Memora HDR row H44, INTERFACE.md part 4): changed
//! sensor values, size, areas and levels for an open picture - for example
//! a linear DNG whose tone steps the asker undid and which it made smaller.
//!
//! Everything in the request is hostile input. It is checked here completely
//! BEFORE the picture is touched, so a refused `replace` leaves the open
//! picture exactly as it was: the payload must hold exactly
//! width x height x values per pixel x bytes per value, every area must lie
//! inside the new size, and no white level may lie at or below a black
//! level (rawler divides by their difference).

use crate::work::Failure;

/// The new sensor values.
pub enum Values {
    U16(Vec<u16>),
    F32(Vec<f32>),
}

/// What the open picture is now (for the checks and for what is kept).
pub struct Own {
    pub cpp: usize,
    pub white_levels: Vec<u32>,
    /// Black levels as fractions `n / d`.
    pub black_levels: Vec<(u32, u32)>,
    /// Width, height and values per pixel of the black pattern.
    pub black_pattern: [usize; 3],
    /// left, top, width, height
    pub active_area: Option<[usize; 4]>,
    pub crop_area: Option<[usize; 4]>,
}

/// Black levels as fractions `n / d`, with the width, height and values
/// per pixel of their pattern.
pub type BlackLevels = (Vec<(u32, u32)>, [usize; 3]);

/// A checked `replace`: everything the picture is after it.
pub struct Replacement {
    pub width: usize,
    pub height: usize,
    pub values: Values,
    /// `None`: the picture's own levels stay.
    pub white_levels: Option<Vec<u32>>,
    pub black: Option<BlackLevels>,
    /// The areas after the replace (`None`: no such area).
    pub active_area: Option<[usize; 4]>,
    pub crop_area: Option<[usize; 4]>,
}

fn refuse(text: impl Into<String>) -> Failure {
    Failure::new("request", text)
}

fn number(key: &str, text: &str) -> Result<usize, Failure> {
    text.trim().parse::<usize>().map_err(|_| refuse(format!("`{key}` is not a whole number: {text:?}")))
}

fn numbers(key: &str, text: &str) -> Result<Vec<usize>, Failure> {
    text.split_whitespace().map(|t| number(key, t)).collect()
}

/// An area of the request (`left top width height`, or `none`), checked to
/// lie inside `width` x `height`; absent: the picture's own, if it still fits.
fn area(key: &str, given: Option<&str>, own: Option<[usize; 4]>, width: usize, height: usize) -> Result<Option<[usize; 4]>, Failure> {
    let fits = |a: [usize; 4]| a[2] >= 1 && a[3] >= 1 && a[0].checked_add(a[2]).is_some_and(|r| r <= width) && a[1].checked_add(a[3]).is_some_and(|b| b <= height);
    match given.map(str::trim) {
        Some("none") => Ok(None),
        Some(text) => {
            let v = numbers(key, text)?;
            let a: [usize; 4] = v.try_into().map_err(|_| refuse(format!("`{key}` is not four numbers (left top width height): {text:?}")))?;
            if fits(a) {
                Ok(Some(a))
            } else {
                Err(refuse(format!("`{key}` {text} does not lie inside the new size {width} x {height} (or has no size)")))
            }
        }
        None => match own {
            Some(a) if !fits(a) => Err(refuse(format!("the picture's own `{key}` ({} {} {} {}) does not fit into the new size {width} x {height}; give `{key}` (or `{key}=none`)", a[0], a[1], a[2], a[3]))),
            other => Ok(other),
        },
    }
}

/// Checks a `replace` request against the open picture. `get` reads a key
/// of the request; `payload` is its payload (the new sensor values).
pub fn check<'a>(get: impl Fn(&str) -> Option<&'a str>, payload: Vec<u8>, own: &Own) -> Result<Replacement, Failure> {
    let width = number("width", get("width").ok_or_else(|| refuse("no `width` given"))?)?;
    let height = number("height", get("height").ok_or_else(|| refuse("no `height` given"))?)?;
    if width == 0 || height == 0 {
        return Err(refuse(format!("a picture of {width} x {height} pixels")));
    }
    if let Some(cpp) = get("cpp") {
        if number("cpp", cpp)? != own.cpp {
            return Err(refuse(format!("`cpp` {cpp}: the values per pixel of an open picture stay {}", own.cpp)));
        }
    }
    let bytes = match get("sample") {
        Some("u16") => 2,
        Some("f32") => 4,
        Some(other) => return Err(refuse(format!("unknown `sample` {other:?} (u16 or f32)"))),
        None => return Err(refuse("no `sample` given (u16 or f32)")),
    };
    let wanted = width.checked_mul(height).and_then(|n| n.checked_mul(own.cpp)).and_then(|n| n.checked_mul(bytes));
    if wanted != Some(payload.len()) {
        return Err(refuse(format!(
            "the payload holds {} bytes; {width} x {height} pixels x {} values x {bytes} bytes is {}",
            payload.len(),
            own.cpp,
            wanted.map(|n| n.to_string()).unwrap_or_else(|| "too many".to_string())
        )));
    }
    let white_levels = match get("white_levels") {
        None => None,
        Some(text) => {
            let v: Vec<u32> = text.split_whitespace().map(|t| t.parse::<u32>().map_err(|_| refuse(format!("`white_levels` holds no whole number: {text:?}")))).collect::<Result<_, _>>()?;
            if v.is_empty() || v.len() > 4 {
                return Err(refuse(format!("`white_levels` must be 1 to 4 numbers: {text:?}")));
            }
            Some(v)
        }
    };
    let black = match get("black_levels") {
        None => None,
        Some(text) => {
            let levels: Vec<(u32, u32)> = text
                .split_whitespace()
                .map(|t| {
                    let (n, d) = t.split_once('/').unwrap_or((t, "1"));
                    match (n.parse::<u32>(), d.parse::<u32>()) {
                        (Ok(_), Ok(0)) => Err(refuse(format!("a black level divided by zero: {t}"))),
                        (Ok(n), Ok(d)) => Ok((n, d)),
                        _ => Err(refuse(format!("a black level that is no fraction n/d: {t}"))),
                    }
                })
                .collect::<Result<_, _>>()?;
            let pattern = match get("black_pattern") {
                None => own.black_pattern,
                Some(p) => {
                    let v = numbers("black_pattern", p)?;
                    v.try_into().map_err(|_| refuse(format!("`black_pattern` is not three numbers (width height values per pixel): {p:?}")))?
                }
            };
            if pattern[0] == 0 || pattern[1] == 0 || pattern[0] > 64 || pattern[1] > 64 || pattern[2] != own.cpp {
                return Err(refuse(format!("a black pattern of {} x {} x {} for a picture of {} values per pixel", pattern[0], pattern[1], pattern[2], own.cpp)));
            }
            if levels.len() != pattern[0] * pattern[1] * pattern[2] {
                return Err(refuse(format!("{} black levels for a pattern of {} x {} x {}", levels.len(), pattern[0], pattern[1], pattern[2])));
            }
            Some((levels, pattern))
        }
    };
    if white_levels.is_some() || black.is_some() {
        let whites = white_levels.as_ref().unwrap_or(&own.white_levels);
        let blacks = black.as_ref().map(|b| &b.0).unwrap_or(&own.black_levels);
        let highest_black = blacks.iter().map(|&(n, d)| n as f64 / d.max(1) as f64).fold(0.0f64, f64::max);
        if let Some(w) = whites.iter().find(|&&w| w as f64 <= highest_black) {
            return Err(refuse(format!("the white level {w} does not lie above the black level {highest_black}: the develop would divide by zero")));
        }
    }
    let active_area = area("active_area", get("active_area"), own.active_area, width, height)?;
    let crop_area = area("crop_area", get("crop_area"), own.crop_area, width, height)?;
    let values = if bytes == 2 {
        Values::U16(payload.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect())
    } else {
        Values::F32(payload.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
    };
    Ok(Replacement { width, height, values, white_levels, black, active_area, crop_area })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own() -> Own {
        Own { cpp: 3, white_levels: vec![65535; 3], black_levels: vec![(0, 1); 3], black_pattern: [1, 1, 3], active_area: Some([2, 1, 6, 5]), crop_area: Some([3, 2, 4, 3]) }
    }

    fn ask(pairs: &[(&str, &str)], payload_len: usize) -> Result<Replacement, Failure> {
        let pairs: Vec<(String, String)> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        check(|k| pairs.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str()), vec![0u8; payload_len], &own())
    }

    #[test]
    fn a_whole_replace_is_taken() {
        let r = ask(&[("width", "4"), ("height", "3"), ("sample", "u16"), ("active_area", "none"), ("crop_area", "1 1 2 2"), ("white_levels", "1000"), ("black_levels", "10/1 20/2 15"), ("black_pattern", "1 1 3")], 4 * 3 * 3 * 2).expect("taken");
        assert_eq!((r.width, r.height, r.active_area, r.crop_area), (4, 3, None, Some([1, 1, 2, 2])));
        assert_eq!(r.white_levels, Some(vec![1000]));
        assert_eq!(r.black, Some((vec![(10, 1), (20, 2), (15, 1)], [1, 1, 3])));
        assert!(matches!(r.values, Values::U16(ref v) if v.len() == 36));
        // The same size keeps the own areas and levels.
        let r = ask(&[("width", "8"), ("height", "6"), ("sample", "f32")], 8 * 6 * 3 * 4).expect("taken");
        assert_eq!((r.active_area, r.crop_area, r.white_levels.is_none(), r.black.is_none()), (Some([2, 1, 6, 5]), Some([3, 2, 4, 3]), true, true));
        assert!(matches!(r.values, Values::F32(ref v) if v.len() == 144));
    }

    #[test]
    fn every_hostile_replace_is_refused_in_words() {
        type Case<'a> = (&'a str, Vec<(&'a str, &'a str)>, usize);
        let full = 8 * 6 * 3 * 2;
        let cases: [Case; 16] = [
            ("short payload", vec![("width", "8"), ("height", "6"), ("sample", "u16")], full - 1),
            ("long payload", vec![("width", "8"), ("height", "6"), ("sample", "u16")], full + 2),
            ("no width", vec![("height", "6"), ("sample", "u16")], full),
            ("zero height", vec![("width", "8"), ("height", "0"), ("sample", "u16")], 0),
            ("no sample", vec![("width", "8"), ("height", "6")], full),
            ("other cpp", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("cpp", "1")], full),
            ("overflow", vec![("width", "4294967296"), ("height", "4294967296"), ("sample", "u16")], full),
            ("negative", vec![("width", "-8"), ("height", "6"), ("sample", "u16")], full),
            ("crop outside", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("crop_area", "6 4 4 3")], full),
            ("crop near the largest number", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("crop_area", "18446744073709551615 0 2 2")], full),
            ("own crop no longer fits", vec![("width", "4"), ("height", "3"), ("sample", "u16")], 4 * 3 * 3 * 2),
            ("white at black", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("white_levels", "0")], full),
            ("black above own white", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("black_levels", "70000 0 0")], full),
            ("divided by zero", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("black_levels", "1/0 0 0")], full),
            ("pattern count", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("black_levels", "0 0 0 0"), ("black_pattern", "2 1 3")], full),
            ("five white levels", vec![("width", "8"), ("height", "6"), ("sample", "u16"), ("white_levels", "1 2 3 4 5")], full),
        ];
        for (what, pairs, len) in cases {
            match ask(&pairs, len) {
                Ok(_) => panic!("{what}: taken"),
                Err(f) => {
                    assert_eq!(f.stage, "request", "{what}");
                    assert!(!f.message.is_empty(), "{what}");
                }
            }
        }
    }
}
