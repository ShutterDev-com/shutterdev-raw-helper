// shutterdev-raw-helper - reads camera RAW files for other programs.
// Copyright (C) 2026 ShutterDev
//
// This program is free software; you can redistribute it and/or modify it
// under the terms of the GNU Lesser General Public License as published by
// the Free Software Foundation, version 2.1 only. See the file LICENSE.

//! One message on the pipe (INTERFACE.md, part "Frames"):
//!
//! ```text
//! 4 bytes   "SRH1"
//! u32 LE    length of the head (at most 1 MiB)
//! head      UTF-8 text: the message name, then "key=value" lines, "\n" between lines
//! u64 LE    length of the payload
//! payload   bytes
//! ```

use std::io::{self, Read, Write};

/// The first four bytes of every frame.
pub const MAGIC: [u8; 4] = *b"SRH1";

/// The longest head that is read.
pub const MAX_HEAD: u32 = 1 << 20;

/// The longest payload the helper takes from the asker (the bytes of a RAW
/// file given as `source=bytes`).
pub const MAX_PAYLOAD_IN: u64 = 2 << 30;

/// One message: its name, its fields in order, its payload.
#[derive(Debug, Default)]
pub struct Message {
    /// The first line of the head ("hello", "open", "ok", "error", ...).
    pub name: String,
    /// The "key=value" lines, in order.
    pub fields: Vec<(String, String)>,
    /// The bytes after the head.
    pub payload: Vec<u8>,
}

impl Message {
    /// The value of the first field named `key`.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

/// Read one message; `Ok(None)` when the stream ends before a frame begins.
pub fn read_message(r: &mut impl Read) -> io::Result<Option<Message>> {
    let mut magic = [0u8; 4];
    match r.read(&mut magic[..1])? {
        0 => return Ok(None),
        _ => r.read_exact(&mut magic[1..])?,
    }
    if magic != MAGIC {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "a frame does not begin with SRH1"));
    }
    let mut four = [0u8; 4];
    r.read_exact(&mut four)?;
    let head_len = u32::from_le_bytes(four);
    if head_len > MAX_HEAD {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "a head longer than 1 MiB"));
    }
    let mut head = vec![0u8; head_len as usize];
    r.read_exact(&mut head)?;
    let mut eight = [0u8; 8];
    r.read_exact(&mut eight)?;
    let payload_len = u64::from_le_bytes(eight);
    if payload_len > MAX_PAYLOAD_IN {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "a payload longer than 2 GiB"));
    }
    let mut payload = Vec::new();
    payload.try_reserve_exact(payload_len as usize).map_err(|_| io::Error::new(io::ErrorKind::OutOfMemory, "no memory for the payload"))?;
    r.take(payload_len).read_to_end(&mut payload)?;
    if payload.len() as u64 != payload_len {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the payload ended early"));
    }
    let head = String::from_utf8(head).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "a head that is not UTF-8"))?;
    let mut lines = head.split('\n').map(|l| l.trim_end_matches('\r'));
    let name = lines.next().unwrap_or_default().to_string();
    let fields = lines.filter(|l| !l.is_empty()).map(|l| match l.split_once('=') {
        Some((k, v)) => (k.to_string(), v.to_string()),
        None => (l.to_string(), String::new()),
    });
    Ok(Some(Message { name, fields: fields.collect(), payload }))
}

/// A value as one line (line breaks become spaces).
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The head of a frame: magic, head length, head, payload length (the
/// payload itself is written after it by the caller).
pub fn frame_head(name: &str, fields: &[(String, String)], payload_len: u64) -> Vec<u8> {
    let mut head = String::from(name);
    for (k, v) in fields {
        head.push('\n');
        head.push_str(k);
        head.push('=');
        head.push_str(&v.replace(['\n', '\r'], " "));
    }
    let mut out = Vec::with_capacity(head.len() + 16);
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&(head.len() as u32).to_le_bytes());
    out.extend_from_slice(head.as_bytes());
    out.extend_from_slice(&payload_len.to_le_bytes());
    out
}

/// Write one whole frame and flush.
pub fn write_frame(w: &mut impl Write, name: &str, fields: &[(String, String)], payload: &[u8]) -> io::Result<()> {
    w.write_all(&frame_head(name, fields, payload.len() as u64))?;
    w.write_all(payload)?;
    w.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_goes_both_ways() {
        let mut buf = Vec::new();
        let fields = vec![("id".to_string(), "7".to_string()), ("message".to_string(), "two\nlines".to_string())];
        write_frame(&mut buf, "error", &fields, b"abc").unwrap();
        let m = read_message(&mut &buf[..]).unwrap().unwrap();
        assert_eq!(m.name, "error");
        assert_eq!(m.get("id"), Some("7"));
        assert_eq!(m.get("message"), Some("two lines"));
        assert_eq!(m.payload, b"abc");
        assert!(read_message(&mut &b""[..]).unwrap().is_none());
    }

    #[test]
    fn a_bad_frame_is_an_error_not_a_crash() {
        assert!(read_message(&mut &b"XXXX\0\0\0\0"[..]).is_err());
        let mut long = MAGIC.to_vec();
        long.extend_from_slice(&(MAX_HEAD + 1).to_le_bytes());
        assert!(read_message(&mut &long[..]).is_err());
        let mut cut = Vec::new();
        write_frame(&mut cut, "hello", &[], b"0123456789").unwrap();
        cut.truncate(cut.len() - 3);
        assert!(read_message(&mut &cut[..]).is_err());
    }
}
