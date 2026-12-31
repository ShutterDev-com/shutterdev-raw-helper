// shutterdev-raw-helper - reads camera RAW files for other programs.
// Copyright (C) 2026 ShutterDev
//
// This program is free software; you can redistribute it and/or modify it
// under the terms of the GNU Lesser General Public License as published by
// the Free Software Foundation, version 2.1 only. See the file LICENSE.

//! What every decoder shares: the failure, the source, the answer and the
//! few steps that do not depend on a decoder. What is asked of rawler is in
//! `rawler_work.rs` (once for rawler 0.7.2, once for the build option
//! rawler 0.8.0), what is asked of rawloader in `rawloader_work.rs`.

use std::panic::{catch_unwind, AssertUnwindSafe};

#[cfg(target_endian = "big")]
compile_error!("the payloads are little-endian; this helper is built for little-endian processors only");

/// Why a request failed: the stage (INTERFACE.md "error") and the words.
#[derive(Debug)]
pub struct Failure {
    /// `source`, `decoder`, `read`, `develop`, `preview`, `request`.
    pub stage: &'static str,
    /// What went wrong, one line.
    pub message: String,
}

impl Failure {
    pub fn new(stage: &'static str, message: impl Into<String>) -> Failure {
        Failure { stage, message: crate::frame::one_line(&message.into()) }
    }
}

/// Where the RAW file comes from.
pub enum Source<'a> {
    /// A path on this PC (opened for reading only).
    Path(&'a str),
    /// The file's bytes, sent by the asker.
    Bytes(Vec<u8>),
}

/// The bytes of an answer.
pub enum Bytes {
    Owned(Vec<u8>),
    U16(Vec<u16>),
    F32(Vec<f32>),
    F32x3(Vec<[f32; 3]>),
    F32x4(Vec<[f32; 4]>),
}

impl Bytes {
    /// The payload as bytes, little-endian (no copy).
    pub fn as_bytes(&self) -> &[u8] {
        fn of<T>(v: &[T]) -> &[u8] {
            // SAFETY: plain numbers without padding, read as bytes within
            // the slice's own length.
            unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
        }
        match self {
            Bytes::Owned(v) => v,
            Bytes::U16(v) => of(v),
            Bytes::F32(v) => of(v),
            Bytes::F32x3(v) => of(v),
            Bytes::F32x4(v) => of(v),
        }
    }
}

/// An answer: its fields and its payload.
pub struct Answer {
    pub fields: Vec<(String, String)>,
    pub payload: Bytes,
}

pub fn field(k: &str, v: impl ToString) -> (String, String) {
    (k.to_string(), v.to_string())
}

pub fn floats(v: &[f32]) -> String {
    v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" ")
}

/// The file's bytes: a path is read into memory once (`std::fs::read`,
/// reading only), bytes are taken as given.
pub fn read_source(source: Source) -> Result<Vec<u8>, Failure> {
    match source {
        Source::Path(p) => std::fs::read(p).map_err(|e| Failure::new("source", format!("the file could not be read: {e}"))),
        Source::Bytes(b) => Ok(b),
    }
}

/// The answer of `preview`: the pixels of a stored picture, as they come.
pub fn preview_answer(picture: image::DynamicImage) -> Answer {
    let (w, h) = (picture.width(), picture.height());
    let (pixel, payload) = match picture {
        image::DynamicImage::ImageLuma8(b) => ("l8", Bytes::Owned(b.into_raw())),
        image::DynamicImage::ImageLumaA8(b) => ("la8", Bytes::Owned(b.into_raw())),
        image::DynamicImage::ImageRgb8(b) => ("rgb8", Bytes::Owned(b.into_raw())),
        image::DynamicImage::ImageRgba8(b) => ("rgba8", Bytes::Owned(b.into_raw())),
        image::DynamicImage::ImageLuma16(b) => ("l16", Bytes::U16(b.into_raw())),
        image::DynamicImage::ImageLumaA16(b) => ("la16", Bytes::U16(b.into_raw())),
        image::DynamicImage::ImageRgb16(b) => ("rgb16", Bytes::U16(b.into_raw())),
        image::DynamicImage::ImageRgba16(b) => ("rgba16", Bytes::U16(b.into_raw())),
        image::DynamicImage::ImageRgb32F(b) => ("rgb32f", Bytes::F32(b.into_raw())),
        image::DynamicImage::ImageRgba32F(b) => ("rgba32f", Bytes::F32(b.into_raw())),
        other => ("rgb8", Bytes::Owned(other.to_rgb8().into_raw())),
    };
    Answer { fields: vec![field("pixel", pixel), field("width", w), field("height", h)], payload }
}

/// The size keys of `camera` as `find` gives them; NOTHING when it finds no
/// size or panics on the way (a decoder's panic inside is caught here): then
/// only these keys are missing and the other camera data still come.
pub fn sizes_or_nothing(find: impl FnOnce() -> Option<Vec<(String, String)>>) -> Vec<(String, String)> {
    match catch_unwind(AssertUnwindSafe(find)) {
        Ok(Some(f)) => f,
        _ => Vec::new(),
    }
}

/// Memora HDR row H44: the key `lens` of `camera` - the lens from rawler's
/// own lens list, as "<make> <model>" (the form the asker that asked for
/// it builds); `None` when nothing is left after trimming.
pub fn lens_text(make: &str, model: &str) -> Option<String> {
    let text = format!("{} {}", make.trim_matches(char::from(0)).trim(), model.trim_matches(char::from(0)).trim());
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Row H41b (point 8a): when the size cannot be found, or the decoder
    /// panics on the way, only the size keys are missing.
    #[test]
    fn no_size_or_a_panic_leaves_only_the_size_keys_out() {
        assert!(sizes_or_nothing(|| None).is_empty());
        let quiet = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let after_panic = sizes_or_nothing(|| panic!("a decoder fell over"));
        std::panic::set_hook(quiet);
        assert!(after_panic.is_empty());
        let found = sizes_or_nothing(|| Some(vec![field("width", 6048), field("height", 4024)]));
        assert_eq!(found, vec![field("width", 6048), field("height", 4024)]);
    }

    /// Row H44: `lens` is "<make> <model>" of rawler's lens list, trimmed;
    /// nothing at all is no lens.
    #[test]
    fn the_lens_is_make_and_model_of_the_list() {
        assert_eq!(lens_text("Sony", "FE 24-70mm F2.8 GM").as_deref(), Some("Sony FE 24-70mm F2.8 GM"));
        assert_eq!(lens_text("", " Sigma 35mm ").as_deref(), Some("Sigma 35mm"));
        assert_eq!(lens_text("Canon\0", "").as_deref(), Some("Canon"));
        assert_eq!(lens_text(" ", "\0"), None);
    }
}
