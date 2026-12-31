// shutterdev-raw-helper - reads camera RAW files for other programs.
// Copyright (C) 2026 ShutterDev
//
// This program is free software; you can redistribute it and/or modify it
// under the terms of the GNU Lesser General Public License as published by
// the Free Software Foundation, version 2.1 only. See the file LICENSE.

// What the helper does with a RAW file through rawler - only rawler's own
// steps, nothing of any asker's look (INTERFACE.md, parts "open" to
// "replace"). This file is included twice by main.rs (Memora HDR row H44):
// once as `rawler07` with `r` = rawler 0.7.2, the helper's own decoder, and
// with the build option `rawler08` once more with `r` = rawler 0.8.0. The
// two rawler versions have the same calls for everything used here.

use std::path::Path;
use std::sync::Arc;

use r::decoders::{Decoder, RawDecodeParams, RawMetadata, WellKnownIFD};
use r::formats::tiff::Rational;
use r::imgop::develop::{Intermediate, ProcessingStep, RawDevelop};
use r::imgop::{Dim2, Point, Rect};
use r::rawimage::{BlackLevel, RawImage, RawImageData, RawPhotometricInterpretation, WhiteLevel};
use r::rawsource::RawSource;
use r::tags::{DngTag, TiffCommonTag};

use crate::replace::{Own, Replacement, Values};
use crate::work::{field, floats, lens_text, preview_answer, read_source, sizes_or_nothing, Answer, Bytes, Failure, Source};

/// The picture type of this rawler.
pub type Picture = RawImage;

fn rect(r: &Rect) -> String {
    format!("{} {} {} {}", r.p.x, r.p.y, r.d.w, r.d.h)
}


/// `open`: decode the sensor data. The picture stays in the helper under a
/// handle; the answer carries everything known about the sensor.
pub fn open(source: Source) -> Result<(RawImage, Vec<(String, String)>), Failure> {
    open_shared(Arc::new(read_source(source)?))
}

/// [`open`] on the file's bytes, read once (Memora HDR row H47: the helper
/// may ask the other rawler for the same bytes).
pub fn open_shared(bytes: Arc<Vec<u8>>) -> Result<(RawImage, Vec<(String, String)>), Failure> {
    let source = RawSource::new_from_shared_vec(bytes);
    let decoder = r::get_decoder(&source).map_err(|e| Failure::new("decoder", e.to_string()))?;
    let raw = decoder.raw_image(&source, &RawDecodeParams::default(), false).map_err(|e| Failure::new("read", e.to_string()))?;
    let fields = sensor_fields(&raw);
    Ok((raw, fields))
}

/// Memora HDR row H47: whether the picture's colour pattern is the usual
/// 2 x 2 (Bayer) - or the picture has none. rawler 0.7.2 develops other
/// patterns (Fujifilm's X-Trans, 6 x 6) about twice too green. (Asked of
/// rawler 0.7.2's picture only.)
#[allow(dead_code)]
pub fn two_by_two(raw: &RawImage) -> bool {
    match &raw.photometric {
        RawPhotometricInterpretation::Cfa(c) => c.cfa.width == 2 && c.cfa.height == 2,
        _ => true,
    }
}

fn photometric_name(p: &RawPhotometricInterpretation) -> &'static str {
    match p {
        RawPhotometricInterpretation::BlackIsZero => "black_is_zero",
        RawPhotometricInterpretation::Cfa(_) => "cfa",
        RawPhotometricInterpretation::LinearRaw => "linear",
    }
}

/// The sensor data of a decoded picture (INTERFACE.md "open").
pub fn sensor_fields(raw: &RawImage) -> Vec<(String, String)> {
    let mut f = vec![
        field("make", &raw.make),
        field("model", &raw.model),
        field("clean_make", &raw.clean_make),
        field("clean_model", &raw.clean_model),
        field("width", raw.width),
        field("height", raw.height),
        field("cpp", raw.cpp),
        field("bits", raw.bps),
    ];
    f.push(field("photometric", photometric_name(&raw.photometric)));
    if let RawPhotometricInterpretation::Cfa(c) = &raw.photometric {
        f.push(field("cfa", &c.cfa.name));
        f.push(field("cfa_size", format!("{} {}", c.cfa.width, c.cfa.height)));
    }
    f.push(field("data", if matches!(raw.data, RawImageData::Float(_)) { "float" } else { "integer" }));
    f.push(field("white_levels", raw.whitelevel.0.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" ")));
    f.push(field("black_levels", raw.blacklevel.levels.iter().map(|r| format!("{}/{}", r.n, r.d)).collect::<Vec<_>>().join(" ")));
    f.push(field("black_pattern", format!("{} {} {}", raw.blacklevel.width, raw.blacklevel.height, raw.blacklevel.cpp)));
    f.push(field("wb_as_shot", floats(&raw.wb_coeffs)));
    f.push(field("xyz_to_cam", floats(&raw.xyz_to_cam.concat())));
    let mut matrices: Vec<_> = raw.color_matrix.iter().collect();
    matrices.sort_by_key(|(k, _)| **k as u16);
    for (illuminant, m) in matrices {
        f.push(field(&format!("color_matrix.{illuminant:?}"), floats(m)));
    }
    if let Some(r) = &raw.active_area {
        f.push(field("active_area", rect(r)));
    }
    if let Some(r) = &raw.crop_area {
        f.push(field("crop_area", rect(r)));
    }
    f.push(field("orientation", raw.orientation.to_u16()));
    f
}

/// `sensor`: the sensor values themselves.
pub fn sensor(raw: &RawImage) -> Answer {
    let (kind, payload) = match &raw.data {
        RawImageData::Integer(v) => ("u16", Bytes::U16(v.clone())),
        RawImageData::Float(v) => ("f32", Bytes::F32(v.clone())),
    };
    Answer { fields: vec![field("width", raw.width), field("height", raw.height), field("cpp", raw.cpp), field("sample", kind)], payload }
}

/// rawler's own develop steps, without its last one (the sRGB curve).
/// Memora HDR row H44: for a linear picture (three values per pixel, a
/// linear DNG) the demosaic step is left out as well, as the asker that
/// asked for it does in its own develop.
/// It has nothing to do there, but while it is in the list rawler counts
/// the default crop from the active area's corner although no active area
/// was cut - the picture came out shifted (helper 0.1.0).
pub fn develop_steps(photometric: &RawPhotometricInterpretation) -> RawDevelop {
    let mut developer = RawDevelop::default();
    developer.steps.retain(|&s| s != ProcessingStep::SRgb);
    if matches!(photometric, RawPhotometricInterpretation::LinearRaw) {
        developer.steps.retain(|&s| s != ProcessingStep::Demosaic);
    }
    developer
}

/// `develop`: rawler's own develop of the picture into plain linear light -
/// its steps without the last one, the sRGB curve ([`develop_steps`]).
/// `white_balance`: in place of the picture's own; `keep_highlights`: the
/// white level is set to the largest number first, so white balance and
/// colour matrix never clip a value on the way. The picture's own values
/// are put back afterwards.
pub fn develop(raw: &mut RawImage, white_balance: Option<[f32; 4]>, keep_highlights: bool) -> Result<Answer, Failure> {
    let saved_wb = raw.wb_coeffs;
    let saved_white = raw.whitelevel.clone();
    if let Some(wb) = white_balance {
        raw.wb_coeffs = wb;
    }
    if keep_highlights {
        for level in raw.whitelevel.0.iter_mut() {
            *level = u32::MAX;
        }
    }
    let developer = develop_steps(&raw.photometric);
    let result = developer.develop_intermediate(raw);
    raw.wb_coeffs = saved_wb;
    raw.whitelevel = saved_white;
    let developed = result.map_err(|e| Failure::new("develop", e.to_string()))?;
    let dim = developed.dim();
    let (kind, payload) = match developed {
        Intermediate::ThreeColor(p) => ("three", Bytes::F32x3(p.data)),
        Intermediate::Monochrome(p) => ("mono", Bytes::F32(p.data)),
        Intermediate::FourColor(p) => ("four", Bytes::F32x4(p.data)),
    };
    Ok(Answer { fields: vec![field("kind", kind), field("width", dim.w), field("height", dim.h), field("sample", "f32")], payload })
}

/// What the open picture is now, for the checks of `replace`.
pub fn own(raw: &RawImage) -> Own {
    let area = |r: &Option<Rect>| r.map(|r| [r.p.x, r.p.y, r.d.w, r.d.h]);
    Own {
        cpp: raw.cpp,
        white_levels: raw.whitelevel.0.clone(),
        black_levels: raw.blacklevel.levels.iter().map(|r| (r.n, r.d)).collect(),
        black_pattern: [raw.blacklevel.width, raw.blacklevel.height, raw.blacklevel.cpp],
        active_area: area(&raw.active_area),
        crop_area: area(&raw.crop_area),
    }
}

/// `replace` (Memora HDR row H44): puts a checked replacement into the open
/// picture. Everything else of the picture (photometric, colour-filter
/// pattern, matrices, white balance, orientation) stays.
pub fn replace(raw: &mut RawImage, new: Replacement) {
    let resized = (new.width, new.height) != (raw.width, raw.height);
    raw.width = new.width;
    raw.height = new.height;
    raw.data = match new.values {
        Values::U16(v) => RawImageData::Integer(v),
        Values::F32(v) => RawImageData::Float(v),
    };
    if let Some(w) = new.white_levels {
        raw.whitelevel = WhiteLevel::new(w);
    }
    if let Some((levels, p)) = new.black {
        let levels: Vec<Rational> = levels.into_iter().map(|(n, d)| Rational::new(n, d)).collect();
        raw.blacklevel = BlackLevel::new(&levels, p[0], p[1], p[2]);
    }
    let area = |a: Option<[usize; 4]>| a.map(|a| Rect::new(Point::new(a[0], a[1]), Dim2::new(a[2], a[3])));
    raw.active_area = area(new.active_area);
    raw.crop_area = area(new.crop_area);
    if resized {
        // The masked areas belong to the old sensor size.
        raw.blackareas.clear();
    }
}

/// `preview`: the preview the camera stored in the file, else a stored
/// full-size picture (rawler's `extract_preview_pixels`), as pixels.
pub fn preview(source: Source) -> Result<Answer, Failure> {
    let params = RawDecodeParams::default();
    let picture = match source {
        // As rawler's own `analyze::extract_preview_pixels` does it (the
        // file mapped for reading only).
        Source::Path(p) => r::analyze::extract_preview_pixels(Path::new(p), &params).map_err(|e| Failure::new("preview", e.to_string()))?,
        Source::Bytes(b) => return preview_shared(Arc::new(b)),
    };
    Ok(preview_answer(picture))
}

/// [`preview`] of a file's bytes (row H47: kept for the other rawler).
pub fn preview_shared(bytes: Arc<Vec<u8>>) -> Result<Answer, Failure> {
    let params = RawDecodeParams::default();
    let source = RawSource::new_from_shared_vec(bytes);
    let decoder = r::get_decoder(&source).map_err(|e| Failure::new("decoder", e.to_string()))?;
    let found = match decoder.preview_image(&source, &params).map_err(|e| Failure::new("preview", e.to_string()))? {
        Some(p) => Some(p),
        None => decoder.full_image(&source, &params).map_err(|e| Failure::new("preview", e.to_string()))?,
    };
    let picture = found.ok_or_else(|| Failure::new("preview", "Unable to extract preview image from RAW"))?;
    Ok(preview_answer(picture))
}

/// `camera`: the camera data rawler knows of the file.
///
/// Memora HDR row H47: a file named by its path is MAPPED for reading
/// (rawler's own `RawSource::new`, as its preview reader does), so only the
/// parts rawler reads for the camera data come from the disk - not the
/// whole 15 to 50 MB of a RAW file (a folder of RAW files is grouped by
/// these answers). The answer is the same as from the file's bytes. A file
/// that cannot be mapped (for example one of 0 bytes) is read as before.
pub fn camera(source: Source) -> Result<Answer, Failure> {
    match source {
        Source::Path(p) => match RawSource::new(Path::new(p)) {
            Ok(mapped) => camera_of(mapped),
            Err(_) => camera_shared(Arc::new(read_source(Source::Path(p))?)),
        },
        Source::Bytes(b) => camera_shared(Arc::new(b)),
    }
}

/// [`camera`] on the file's bytes, read once (row H47).
pub fn camera_shared(bytes: Arc<Vec<u8>>) -> Result<Answer, Failure> {
    camera_of(RawSource::new_from_shared_vec(bytes))
}

fn camera_of(source: RawSource) -> Result<Answer, Failure> {
    let decoder = r::get_decoder(&source).map_err(|e| Failure::new("decoder", e.to_string()))?;
    let md: RawMetadata = decoder.raw_metadata(&source, &RawDecodeParams::default()).map_err(|e| Failure::new("read", e.to_string()))?;
    let e = &md.exif;
    let mut f = vec![field("make", &md.make), field("model", &md.model)];
    let rational = |r: &r::formats::tiff::Rational| format!("{}/{}", r.n, r.d);
    let srational = |r: &r::formats::tiff::SRational| format!("{}/{}", r.n, r.d);
    if let Some(v) = &e.exposure_time {
        f.push(field("exposure_time", rational(v)));
    }
    if let Some(v) = &e.fnumber {
        f.push(field("fnumber", rational(v)));
    }
    if let Some(v) = e.iso_speed_ratings {
        f.push(field("iso_speed_ratings", v));
    }
    if let Some(v) = e.iso_speed {
        f.push(field("iso_speed", v));
    }
    if let Some(v) = &e.exposure_bias {
        f.push(field("exposure_bias", srational(v)));
    }
    if let Some(v) = &e.focal_length {
        f.push(field("focal_length", rational(v)));
    }
    let texts = [
        ("date_time_original", &e.date_time_original),
        ("offset_time_original", &e.offset_time_original),
        ("sub_sec_time_original", &e.sub_sec_time_original),
        ("lens_make", &e.lens_make),
        ("lens_model", &e.lens_model),
    ];
    for (k, v) in texts.into_iter().filter_map(|(k, v)| v.as_ref().map(|v| (k, v))) {
        f.push(field(k, v));
    }
    if let Some(v) = e.orientation {
        f.push(field("orientation", v));
    }
    if let Some(v) = md.rating {
        f.push(field("rating", v));
    }
    // Memora HDR row H41b (point 8a): the sensor's size - the same keys,
    // meaning and numbers as `open` - WITHOUT decoding the picture; row H44:
    // its `photometric` too.
    f.extend(sizes_or_nothing(|| sensor_size(decoder.as_ref(), &source)));
    // Row H44: the date the file was made (used when the picture's own date
    // is missing) and the lens from rawler's lens list.
    if let Some(v) = &e.create_date {
        f.push(field("create_date", v));
    }
    if let Some(v) = md.lens.as_ref().and_then(|l| lens_text(&l.lens_make, &l.lens_model)) {
        f.push(field("lens", v));
    }
    Ok(Answer { fields: f, payload: Bytes::Owned(Vec::new()) })
}

/// The keys `width`, `height` and, where known, `active_area`, `crop_area`
/// and `photometric` of a file, with exactly the values `open` gives
/// ([`sensor_fields`]), without the sensor data.
///
/// rawler asks a decoder for the picture "as a dummy" (`raw_image` with
/// `dummy` = true: sizes and levels, no pixels). Its DNG decoder ignores that
/// and unpacks every pixel anyway (`decoders\dng.rs`, `plain_image_from_ifd`),
/// so for a DNG the tags of its raw part are read here instead
/// (`Decoder::ifd(WellKnownIFD::Raw)`, which only the DNG decoder answers):
/// ImageWidth, ImageLength, ActiveArea (top, left, bottom, right),
/// DefaultCropOrigin / DefaultCropSize (inside the active area) and
/// PhotometricInterpretation, turned into rectangles and names the way rawler
/// turns them for `open`.
fn sensor_size(decoder: &dyn Decoder, source: &RawSource) -> Option<Vec<(String, String)>> {
    let (width, height, active, crop, photometric) = match decoder.ifd(WellKnownIFD::Raw).ok().flatten() {
        Some(raw) => {
            let width = raw.get_entry(TiffCommonTag::ImageWidth)?.force_usize(0);
            let height = raw.get_entry(TiffCommonTag::ImageLength)?.force_usize(0);
            let dim = Dim2::new(width, height);
            // ActiveArea: top, left, bottom, right (DNG); as LTRB offsets.
            let active_offsets = raw.get_entry(DngTag::ActiveArea).map(|a| Rect::new_with_dng(&[a.force_usize(0), a.force_usize(1), a.force_usize(2), a.force_usize(3)]).as_ltrb_offsets(width, height));
            let crop = match (raw.get_entry(DngTag::DefaultCropOrigin), raw.get_entry(DngTag::DefaultCropSize)) {
                (Some(origin), Some(size)) => {
                    let mut r = Rect::new(Point::new(origin.force_usize(0), origin.force_usize(1)), Dim2::new(size.force_usize(0), size.force_usize(1)));
                    // The crop is counted from the active area's corner.
                    if let Some(a) = &active_offsets {
                        r.p.x += a[0];
                        r.p.y += a[1];
                    }
                    Some(Rect::new_with_borders(dim, &r.as_ltrb_offsets(width, height)))
                }
                _ => None,
            };
            let active = active_offsets.map(|a| Rect::new_with_borders(dim, &a));
            // The names rawler's DNG decoder gives these numbers.
            let photometric = match raw.get_entry(TiffCommonTag::PhotometricInt).map(|p| p.force_u32(0)) {
                Some(1) => Some("black_is_zero"),
                Some(32803) => Some("cfa"),
                Some(34892) => Some("linear"),
                _ => None,
            };
            (width, height, active, crop, photometric)
        }
        None => {
            // Every other decoder: rawler's own "dummy" picture, no pixels.
            let raw = decoder.raw_image(source, &RawDecodeParams::default(), true).ok()?;
            (raw.width, raw.height, raw.active_area, raw.crop_area, Some(photometric_name(&raw.photometric)))
        }
    };
    if width == 0 || height == 0 {
        return None;
    }
    let mut f = vec![field("width", width), field("height", height)];
    if let Some(r) = &active {
        f.push(field("active_area", rect(r)));
    }
    if let Some(r) = &crop {
        f.push(field("crop_area", rect(r)));
    }
    if let Some(p) = photometric {
        f.push(field("photometric", p));
    }
    Some(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Row H44: a linear picture is developed without the demosaic step; a
    /// colour-filter picture keeps it. With the demosaic step kept for the
    /// linear picture, its default crop is counted from the active area's
    /// corner and the picture comes out shifted (this test goes red).
    #[test]
    fn a_linear_picture_is_developed_without_demosaic_at_its_crop() {
        use r::decoders::Camera;
        // 6 x 4 pixels, three values each, grey: value 10 * (1 + x + 10 y).
        let (w, h) = (6usize, 4usize);
        let mut data = Vec::new();
        for y in 0..h {
            for x in 0..w {
                data.extend_from_slice(&[(10 * (1 + x + 10 * y)) as u16; 3]);
            }
        }
        let mut raw = RawImage::new_with_data(Camera::new(), RawImageData::Integer(data), w * 3, h, 3, [1.0, 1.0, 1.0, f32::NAN], RawPhotometricInterpretation::LinearRaw, None, Some(WhiteLevel::new(vec![65535u32; 3])), false);
        raw.active_area = Some(Rect::new(Point::new(1, 1), Dim2::new(5, 3)));
        raw.crop_area = Some(Rect::new(Point::new(2, 1), Dim2::new(3, 2)));
        assert!(!develop_steps(&raw.photometric).steps.contains(&ProcessingStep::Demosaic), "a linear picture keeps the demosaic step");
        let answer = develop(&mut raw, None, true).expect("developed");
        assert_eq!(answer.fields[1..3], [field("width", 3), field("height", 2)]);
        let Bytes::F32x3(px) = answer.payload else { panic!("not three values per pixel") };
        // The first value of each pixel against the first pixel: the window at (2, 1).
        let ratio: Vec<f32> = px.iter().map(|p| p[0] / px[0][0]).collect();
        let want: Vec<f32> = [(2, 1), (3, 1), (4, 1), (2, 2), (3, 2), (4, 2)].iter().map(|&(x, y)| (1 + x + 10 * y) as f32 / 13.0).collect();
        for (g, w) in ratio.iter().zip(&want) {
            assert!((g - w).abs() < 1e-4, "the developed picture is not the crop at (2, 1): {ratio:?} against {want:?}");
        }
        let mut bayer = Camera::new();
        bayer.cfa = r::CFA::new("RGGB");
        let cfa = RawPhotometricInterpretation::Cfa(r::rawimage::CFAConfig::new_from_camera(&bayer));
        assert!(develop_steps(&cfa).steps.contains(&ProcessingStep::Demosaic), "a colour-filter picture lost its demosaic step");
        assert!(!develop_steps(&cfa).steps.contains(&ProcessingStep::SRgb) && !develop_steps(&raw.photometric).steps.contains(&ProcessingStep::SRgb));
    }
}
