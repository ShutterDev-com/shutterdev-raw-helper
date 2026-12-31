// shutterdev-raw-helper - reads camera RAW files for other programs.
// Copyright (C) 2026 ShutterDev
//
// This program is free software; you can redistribute it and/or modify it
// under the terms of the GNU Lesser General Public License as published by
// the Free Software Foundation, version 2.1 only.
//
// This program is distributed in the hope that it will be useful, but
// WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the GNU Lesser
// General Public License (the file LICENSE) for more details.

//! The RAW helper: a small program that reads camera RAW files with rawler
//! for another program, and gives back RAW data only - sensor values,
//! sizes, levels, matrices, white balance, camera data, the stored preview,
//! and on request the picture as rawler itself develops it into plain
//! linear light. No look of any asker's program is in here.
//!
//! The asker starts it once and keeps it running while files are read. It
//! talks through the helper's standard input and output: frames as
//! described in INTERFACE.md. The helper ends when its input ends, after
//! the request `end`, or when the asker ends it.
//!
//! A broken file, or a panic inside the decoder, is an answer in words
//! (`error`), never the end of the helper.
//!
//! Memora HDR row H44 (helper 0.2.0, interface 1): the request `replace`,
//! the start argument `--workers=<n>`, rawloader 0.37.1 as a build option
//! that is OFF by default (`rawloader`).
//!
//! Memora HDR row H47: rawler 0.8.0 is ALWAYS inside beside 0.7.2
//! (`decoder=rawler08`). A request that names no decoder is read by rawler
//! 0.7.2 as before - except a picture whose colour pattern is not 2 x 2
//! (X-Trans; 0.7.2 develops it about twice too green), which rawler 0.8.0
//! opens and develops, and a file rawler 0.7.2 does not know at all, which
//! is tried with 0.8.0 too. The answer names the decoder that worked. Every
//! 2 x 2 picture 0.7.2 reads is answered exactly as by helper 0.1.0
//! (tests\same_as_0_1_0.rs).

mod frame;
mod replace;
mod shm;
mod work;

/// rawler 0.7.2 - the helper's own decoder (`decoder=rawler`).
mod rawler07 {
    use rawler as r;
    include!("rawler_work.rs");
}

/// rawler 0.8.0 (`decoder=rawler08`), always inside since row H47.
mod rawler08_work {
    use rawler08 as r;
    include!("rawler_work.rs");
}

/// The build option `rawloader`: rawloader 0.37.1 (`decoder=rawloader`).
#[cfg(feature = "rawloader")]
mod rawloader_work;

use std::collections::HashMap;
use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Mutex};

use frame::{one_line, Message};
use work::{Answer, Bytes, Failure, Source};

/// The version of the interface (INTERFACE.md). An asker refuses a helper
/// with another one.
pub const INTERFACE_VERSION: u32 = 1;

/// The helper's name in `hello`.
pub const HELPER_NAME: &str = "shutterdev-raw-helper";

/// The helper's own version.
pub const HELPER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Memora HDR row H44: every request this helper knows, as `hello` names
/// them (`requests=`).
pub const REQUESTS: &str = "hello open sensor develop preview camera replace close release end";

/// The requests whose answers come from a decoder (they carry `decoder=`).
const DECODER_REQUESTS: [&str; 6] = ["open", "sensor", "develop", "preview", "camera", "replace"];

/// How many requests are worked on at the same time without `--workers`.
const WORKERS: usize = 3;

/// The most workers `--workers=<n>` may ask for (row H44). One develop of a
/// 33 megapixel picture needs about 1 GB.
const MAX_WORKERS: usize = 16;

/// How many pictures may be open at the same time (`open` without `close`).
const MAX_OPEN: usize = 16;

/// How many answers may wait in shared memory for their `release`.
const MAX_SECTIONS: usize = 32;

/// A decoder inside this helper (Memora HDR rows H41b and H44).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Decoder {
    /// rawler 0.7.2, the helper's own; used when a request names none
    /// (row H47: but see [`open_by_itself`]).
    Rawler,
    /// rawler 0.8.0 (row H47: always inside).
    Rawler08,
    #[cfg(feature = "rawloader")]
    Rawloader,
}

impl Decoder {
    /// Every decoder inside, the helper's own first.
    pub const ALL: &'static [Decoder] = &[
        Decoder::Rawler,
        Decoder::Rawler08,
        #[cfg(feature = "rawloader")]
        Decoder::Rawloader,
    ];

    /// The name in `decoder=` (the part before the version in `decoders=`).
    pub fn name(self) -> &'static str {
        match self {
            Decoder::Rawler => "rawler",
            Decoder::Rawler08 => "rawler08",
            #[cfg(feature = "rawloader")]
            Decoder::Rawloader => "rawloader",
        }
    }

    /// The version pinned in Cargo.toml.
    pub fn version(self) -> &'static str {
        match self {
            Decoder::Rawler => "0.7.2",
            Decoder::Rawler08 => "0.8.0",
            #[cfg(feature = "rawloader")]
            Decoder::Rawloader => "0.37.1",
        }
    }
}

/// The decoders inside and their versions, as `hello` says them
/// (`decoders=`): "rawler 0.7.2, rawler08 0.8.0" without the build option.
pub fn decoders_text() -> String {
    Decoder::ALL.iter().map(|d| format!("{} {}", d.name(), d.version())).collect::<Vec<_>>().join(", ")
}

fn decoder_names() -> String {
    Decoder::ALL.iter().map(|d| d.name()).collect::<Vec<_>>().join(", ")
}

/// An open picture, with the decoder that read it. (Each lives once per
/// handle behind its own lock; the sizes of the variants do not matter.)
#[allow(clippy::large_enum_variant)]
pub enum Picture {
    Rawler(rawler07::Picture),
    Rawler08(rawler08_work::Picture),
    #[cfg(feature = "rawloader")]
    Rawloader(rawloader_work::Picture),
}

impl Picture {
    fn decoder(&self) -> Decoder {
        match self {
            Picture::Rawler(_) => Decoder::Rawler,
            Picture::Rawler08(_) => Decoder::Rawler08,
            #[cfg(feature = "rawloader")]
            Picture::Rawloader(_) => Decoder::Rawloader,
        }
    }
}

/// Everything the workers share.
struct State {
    out: Mutex<std::io::Stdout>,
    handles: Mutex<HashMap<u64, Arc<Mutex<Picture>>>>,
    sections: Mutex<HashMap<String, shm::Section>>,
    next: AtomicU64,
    workers: usize,
}

fn field(k: &str, v: impl ToString) -> (String, String) {
    (k.to_string(), v.to_string())
}

impl State {
    /// Send one answer (the whole frame at once, so answers of several
    /// workers never mix).
    fn send(&self, name: &str, fields: &[(String, String)], payload: &[u8]) {
        let mut out = self.out.lock().unwrap_or_else(|p| p.into_inner());
        // A failed write means the asker is gone; the input then ends too.
        let _ = frame::write_frame(&mut *out, name, fields, payload);
    }

    fn error(&self, id: &str, f: Failure) {
        self.send("error", &[field("id", id), field("stage", f.stage), field("message", f.message)], &[]);
    }

    /// An error of a decoder request: it names the decoder too, unless the
    /// request itself was wrong (`stage=request`: no decoder was asked).
    fn decoder_error(&self, id: &str, f: Failure, decoder: Decoder) {
        if f.stage == "request" {
            return self.error(id, f);
        }
        self.send("error", &[field("id", id), field("stage", f.stage), field("message", f.message), field("decoder", decoder.name())], &[]);
    }

    /// Send an answer with its payload through the pipe or shared memory,
    /// as the request asked (`transfer`).
    fn answer(&self, id: &str, request: &Message, a: Answer) {
        let mut fields = vec![field("id", id)];
        fields.extend(a.fields);
        let size = a.payload.as_bytes().len();
        if request.get("transfer") == Some("shm") && size > 0 {
            if self.sections.lock().map(|s| s.len()).unwrap_or(MAX_SECTIONS) >= MAX_SECTIONS {
                return self.error(id, Failure::new("request", format!("{MAX_SECTIONS} answers wait in shared memory for their release")));
            }
            let n = self.next.fetch_add(1, Ordering::Relaxed);
            let name = format!("Local\\{HELPER_NAME}-{}-{n}", std::process::id());
            let made = shm::Section::create(&name, a.payload.as_bytes());
            // The helper's own copy goes before the asker maps the section.
            drop(a.payload);
            match made {
                Ok(section) => {
                    if let Ok(mut s) = self.sections.lock() {
                        s.insert(name.clone(), section);
                    }
                    fields.push(field("payload", "shm"));
                    fields.push(field("shm_name", &name));
                    fields.push(field("shm_size", size));
                    self.send("ok", &fields, &[]);
                }
                Err(e) => self.error(id, Failure::new("request", e)),
            }
        } else {
            fields.push(field("payload", "inline"));
            self.send("ok", &fields, a.payload.as_bytes());
        }
    }
}

/// The source of a request (`source=path` with `path=`, or `source=bytes`
/// with the payload).
fn source_of(m: &mut Message) -> Result<Source<'_>, Failure> {
    match m.get("source") {
        Some("bytes") => Ok(Source::Bytes(std::mem::take(&mut m.payload))),
        Some("path") | None => match m.fields.iter().find(|(k, _)| k == "path") {
            Some((_, p)) if !p.is_empty() => Ok(Source::Path(p.as_str())),
            _ => Err(Failure::new("request", "no path given")),
        },
        Some(other) => Err(Failure::new("request", format!("unknown source {other:?}"))),
    }
}

fn handle_of(state: &State, m: &Message) -> Result<(u64, Arc<Mutex<Picture>>), Failure> {
    let n: u64 = m.get("handle").and_then(|h| h.parse().ok()).ok_or_else(|| Failure::new("request", "no handle given"))?;
    let h = state.handles.lock().map_err(|_| Failure::new("request", "the handle list is broken"))?.get(&n).cloned();
    h.map(|h| (n, h)).ok_or_else(|| Failure::new("request", format!("no open picture {n}")))
}

fn white_balance_of(m: &Message) -> Result<Option<[f32; 4]>, Failure> {
    let Some(text) = m.get("wb") else { return Ok(None) };
    let v: Vec<f32> = text.split_whitespace().map(|x| x.parse::<f32>()).collect::<Result<_, _>>().map_err(|_| Failure::new("request", format!("a white balance that is not four numbers: {text}")))?;
    let wb: [f32; 4] = v.try_into().map_err(|_| Failure::new("request", format!("a white balance that is not four numbers: {text}")))?;
    Ok(Some(wb))
}

/// Memora HDR row H41b (point 8b): a request may name the decoder it wants
/// (`decoder=<name>`); a name this helper does not have is an error of the
/// request - never silently another decoder. Without a name: the helper's
/// own decoder, rawler 0.7.2.
fn decoder_asked(m: &Message) -> Result<Decoder, Failure> {
    match m.get("decoder") {
        None => Ok(Decoder::Rawler),
        Some(name) => Decoder::ALL.iter().copied().find(|d| d.name() == name).ok_or_else(|| Failure::new("request", format!("no decoder named {name:?} in this helper (it has: {})", decoder_names()))),
    }
}

/// A request on an open picture reads it with the decoder that opened it; a
/// request that names another decoder is wrong (row H44).
fn same_decoder(asked: Option<&str>, picture: Decoder, n: u64) -> Result<(), Failure> {
    match asked {
        Some(name) if name != picture.name() => Err(Failure::new("request", format!("picture {n} was opened by the decoder {}, not {name}", picture.name()))),
        _ => Ok(()),
    }
}

/// A request a decoder does not offer (rawloader only reads).
#[allow(dead_code)]
fn not_offered(decoder: Decoder, what: &str) -> Failure {
    Failure::new("request", format!("the decoder {} {what}", decoder.name()))
}

/// Memora HDR row H47: `open` of a request that names no decoder. rawler
/// 0.7.2 opens the file as before; when the picture's colour pattern is not
/// 2 x 2, rawler 0.8.0 opens the same bytes and its picture is kept (0.7.2's
/// is kept only if 0.8.0 fails). A file 0.7.2 does not know at all (`stage`
/// decoder) is tried with 0.8.0; when that fails too, 0.7.2's words are
/// the answer, as before. The file is read once.
fn open_by_itself(source: Source) -> Result<Opened, Failure> {
    let bytes = Arc::new(work::read_source(source)?);
    match rawler07::open_shared(bytes.clone()) {
        Ok((raw, fields)) if rawler07::two_by_two(&raw) => Ok((Picture::Rawler(raw), fields, Decoder::Rawler)),
        Ok((raw, fields)) => match rawler08_work::open_shared(bytes) {
            Ok((other, other_fields)) => Ok((Picture::Rawler08(other), other_fields, Decoder::Rawler08)),
            Err(_) => Ok((Picture::Rawler(raw), fields, Decoder::Rawler)),
        },
        Err(f) if f.stage == "decoder" => rawler08_work::open_shared(bytes).map(|(p, fields)| (Picture::Rawler08(p), fields, Decoder::Rawler08)).map_err(|_| f),
        Err(f) => Err(f),
    }
}

/// An opened picture, the keys of its answer, and the decoder that read it.
type Opened = (Picture, Vec<(String, String)>, Decoder);

/// Row H47: `camera` of a request that names no decoder - rawler 0.7.2's
/// answer; for a file 0.7.2 does not know at all, rawler 0.8.0's (else
/// 0.7.2's words). The camera data of a picture whose pattern is not 2 x 2
/// stay 0.7.2's: only its colours were wrong. A path is mapped, not read
/// whole (`rawler_work::camera`).
fn camera_by_itself(source: Source) -> Result<(Answer, Decoder), Failure> {
    match source {
        Source::Path(p) => match rawler07::camera(Source::Path(p)) {
            Err(f) if f.stage == "decoder" => rawler08_work::camera(Source::Path(p)).map(|a| (a, Decoder::Rawler08)).map_err(|_| f),
            other => other.map(|a| (a, Decoder::Rawler)),
        },
        Source::Bytes(b) => {
            let bytes = Arc::new(b);
            match rawler07::camera_shared(bytes.clone()) {
                Err(f) if f.stage == "decoder" => rawler08_work::camera_shared(bytes).map(|a| (a, Decoder::Rawler08)).map_err(|_| f),
                other => other.map(|a| (a, Decoder::Rawler)),
            }
        }
    }
}

/// Row H47: `preview` of a request that names no decoder - rawler 0.7.2's;
/// when it finds none (or does not know the file), rawler 0.8.0 is asked,
/// and when that finds none either, 0.7.2's words are the answer.
fn preview_by_itself(source: Source) -> Result<(Answer, Decoder), Failure> {
    let retry = |f: &Failure| f.stage != "request" && f.stage != "source";
    match source {
        Source::Path(p) => match rawler07::preview(Source::Path(p)) {
            Err(f) if retry(&f) => rawler08_work::preview(Source::Path(p)).map(|a| (a, Decoder::Rawler08)).map_err(|_| f),
            other => other.map(|a| (a, Decoder::Rawler)),
        },
        Source::Bytes(b) => {
            let bytes = Arc::new(b);
            match rawler07::preview_shared(bytes.clone()) {
                Err(f) if retry(&f) => rawler08_work::preview_shared(bytes).map(|a| (a, Decoder::Rawler08)).map_err(|_| f),
                other => other.map(|a| (a, Decoder::Rawler)),
            }
        }
    }
}

/// One request that takes time (decoding), on a worker.
fn work(state: &State, mut m: Message) {
    let id = m.get("id").unwrap_or("0").to_string();
    let name = m.name.clone();
    let from_decoder = DECODER_REQUESTS.contains(&name.as_str());
    // The decoder that answers: the one asked, or the one of the handle.
    let mut used = Decoder::Rawler;
    // Row H47: no decoder named - the helper chooses (open, camera, preview).
    let by_itself = m.get("decoder").is_none();
    let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<Option<Answer>, Failure> {
        if from_decoder {
            used = decoder_asked(&m)?;
        }
        match name.as_str() {
            "open" => {
                if state.handles.lock().map(|h| h.len()).unwrap_or(MAX_OPEN) >= MAX_OPEN {
                    return Err(Failure::new("request", format!("{MAX_OPEN} pictures are open; close one first")));
                }
                let source = source_of(&mut m)?;
                let (picture, mut fields) = match used {
                    Decoder::Rawler if by_itself => {
                        let (p, f, d) = open_by_itself(source)?;
                        used = d;
                        (p, f)
                    }
                    Decoder::Rawler => rawler07::open(source).map(|(p, f)| (Picture::Rawler(p), f))?,
                    Decoder::Rawler08 => rawler08_work::open(source).map(|(p, f)| (Picture::Rawler08(p), f))?,
                    #[cfg(feature = "rawloader")]
                    Decoder::Rawloader => rawloader_work::open(source).map(|(p, f)| (Picture::Rawloader(p), f))?,
                };
                let n = state.next.fetch_add(1, Ordering::Relaxed);
                state.handles.lock().map_err(|_| Failure::new("request", "the handle list is broken"))?.insert(n, Arc::new(Mutex::new(picture)));
                fields.insert(0, field("handle", n));
                Ok(Some(Answer { fields, payload: Bytes::Owned(Vec::new()) }))
            }
            "sensor" => {
                let (n, h) = handle_of(state, &m)?;
                let picture = h.lock().map_err(|_| Failure::new("request", "the picture is broken"))?;
                used = picture.decoder();
                same_decoder(m.get("decoder"), used, n)?;
                Ok(Some(match &*picture {
                    Picture::Rawler(raw) => rawler07::sensor(raw),
                    Picture::Rawler08(raw) => rawler08_work::sensor(raw),
                    #[cfg(feature = "rawloader")]
                    Picture::Rawloader(raw) => rawloader_work::sensor(raw),
                }))
            }
            "develop" => {
                let (n, h) = handle_of(state, &m)?;
                let wb = white_balance_of(&m)?;
                let keep = m.get("keep_highlights") == Some("yes");
                let answer = {
                    let mut picture = h.lock().map_err(|_| Failure::new("request", "the picture is broken"))?;
                    used = picture.decoder();
                    same_decoder(m.get("decoder"), used, n)?;
                    match &mut *picture {
                        Picture::Rawler(raw) => rawler07::develop(raw, wb, keep),
                        Picture::Rawler08(raw) => rawler08_work::develop(raw, wb, keep),
                        #[cfg(feature = "rawloader")]
                        Picture::Rawloader(_) => Err(not_offered(used, "does not develop (it only reads sensor data)")),
                    }
                };
                if m.get("close") == Some("yes") {
                    if let Ok(mut handles) = state.handles.lock() {
                        handles.remove(&n);
                    }
                    drop(h);
                }
                answer.map(Some)
            }
            "replace" => {
                let (n, h) = handle_of(state, &m)?;
                let mut picture = h.lock().map_err(|_| Failure::new("request", "the picture is broken"))?;
                used = picture.decoder();
                same_decoder(m.get("decoder"), used, n)?;
                let payload = std::mem::take(&mut m.payload);
                let mut fields = match &mut *picture {
                    Picture::Rawler(raw) => {
                        let new = replace::check(|k| m.get(k), payload, &rawler07::own(raw))?;
                        rawler07::replace(raw, new);
                        rawler07::sensor_fields(raw)
                    }
                    Picture::Rawler08(raw) => {
                        let new = replace::check(|k| m.get(k), payload, &rawler08_work::own(raw))?;
                        rawler08_work::replace(raw, new);
                        rawler08_work::sensor_fields(raw)
                    }
                    #[cfg(feature = "rawloader")]
                    Picture::Rawloader(_) => return Err(not_offered(used, "offers no replace (it only reads sensor data)")),
                };
                fields.insert(0, field("handle", n));
                Ok(Some(Answer { fields, payload: Bytes::Owned(Vec::new()) }))
            }
            "preview" => {
                let source = source_of(&mut m)?;
                match used {
                    Decoder::Rawler if by_itself => {
                        let (a, d) = preview_by_itself(source)?;
                        used = d;
                        Ok(Some(a))
                    }
                    Decoder::Rawler => rawler07::preview(source).map(Some),
                    Decoder::Rawler08 => rawler08_work::preview(source).map(Some),
                    #[cfg(feature = "rawloader")]
                    Decoder::Rawloader => Err(not_offered(used, "reads no stored preview")),
                }
            }
            "camera" => {
                let source = source_of(&mut m)?;
                match used {
                    Decoder::Rawler if by_itself => {
                        let (a, d) = camera_by_itself(source)?;
                        used = d;
                        Ok(Some(a))
                    }
                    Decoder::Rawler => rawler07::camera(source).map(Some),
                    Decoder::Rawler08 => rawler08_work::camera(source).map(Some),
                    #[cfg(feature = "rawloader")]
                    Decoder::Rawloader => rawloader_work::camera(source).map(Some),
                }
            }
            other => Err(Failure::new("request", format!("unknown request {other:?}"))),
        }
    }));
    match outcome {
        Ok(Ok(Some(mut answer))) => {
            // Row H41b (point 8b): every answer that comes from a decoder names it.
            if from_decoder {
                answer.fields.push(field("decoder", used.name()));
            }
            state.answer(&id, &m, answer)
        }
        Ok(Ok(None)) => {}
        Ok(Err(f)) if from_decoder => state.decoder_error(&id, f, used),
        Ok(Err(f)) => state.error(&id, f),
        Err(payload) => {
            let what = payload.downcast_ref::<String>().map(String::as_str).or_else(|| payload.downcast_ref::<&str>().copied()).unwrap_or("no reason given");
            state.decoder_error(&id, Failure::new("panic", what), used);
        }
    }
}

fn hello_fields(id: &str, workers: usize) -> Vec<(String, String)> {
    let transfers = if shm::SHM_OFFERED { "pipe shm" } else { "pipe" };
    vec![
        field("id", id),
        field("interface", INTERFACE_VERSION),
        field("helper", HELPER_NAME),
        field("version", HELPER_VERSION),
        field("decoders", decoders_text()),
        field("transfers", transfers),
        // Row H44: what an asker may ask, and how many requests run at once.
        field("requests", REQUESTS),
        field("workers", workers),
        field("payload", "inline"),
    ]
}

/// Row H44: the number of workers from the start argument `--workers=<n>`
/// (1 to [`MAX_WORKERS`]); 3 without it. A wrong value is the mistake of the
/// program that starts the helper: `Err` with the words for it.
fn workers_from(args: impl Iterator<Item = String>) -> Result<usize, String> {
    let mut workers = WORKERS;
    for a in args {
        if let Some(n) = a.strip_prefix("--workers=") {
            workers = match n.parse::<usize>() {
                Ok(n) if (1..=MAX_WORKERS).contains(&n) => n,
                _ => return Err(format!("--workers={n}: the number of workers must be 1 to {MAX_WORKERS}")),
            };
        }
    }
    Ok(workers)
}

fn start_workers(state: &Arc<State>) -> SyncSender<Message> {
    let (sender, receiver) = sync_channel::<Message>(64);
    let receiver: Arc<Mutex<Receiver<Message>>> = Arc::new(Mutex::new(receiver));
    for k in 0..state.workers {
        let (state, receiver) = (state.clone(), receiver.clone());
        // 16 MB of stack: decoders recurse (Memora UI-06).
        let _ = std::thread::Builder::new().name(format!("raw-helper-work-{k}")).stack_size(16 << 20).spawn(move || loop {
            let next = receiver.lock().map(|r| r.recv());
            match next {
                Ok(Ok(m)) => work(&state, m),
                _ => break,
            }
        });
    }
    sender
}

fn main() {
    shm::quiet_error_boxes();
    std::panic::set_hook(Box::new(|info| {
        eprintln!("{HELPER_NAME}: caught a panic ({})", one_line(&info.to_string()));
    }));
    if std::env::args().any(|a| a == "--version") {
        println!("{HELPER_NAME} {HELPER_VERSION} (interface {INTERFACE_VERSION}; {})", decoders_text());
        return;
    }
    let workers = match workers_from(std::env::args().skip(1)) {
        Ok(n) => n,
        Err(e) => {
            eprintln!("{HELPER_NAME}: {e}");
            std::process::exit(2);
        }
    };
    if shm::input_is_console() {
        eprintln!("{HELPER_NAME} {HELPER_VERSION}: this program is started by Memora HDR (and other ShutterDev programs) to read camera RAW files. It is not used on its own. See INTERFACE.md.");
        std::process::exit(2);
    }
    let state = Arc::new(State { out: Mutex::new(std::io::stdout()), handles: Mutex::new(HashMap::new()), sections: Mutex::new(HashMap::new()), next: AtomicU64::new(1), workers });
    let workers = start_workers(&state);
    let mut input = std::io::stdin().lock();
    loop {
        let m = match frame::read_message(&mut input) {
            Ok(Some(m)) => m,
            // The input ended: the asker is gone.
            Ok(None) => break,
            Err(e) => {
                // A broken frame: the stream cannot be trusted any more.
                state.send("error", &[field("id", "0"), field("stage", "request"), field("message", one_line(&format!("a broken frame ({e}); the helper ends")))], &[]);
                break;
            }
        };
        let id = m.get("id").unwrap_or("0").to_string();
        match m.name.as_str() {
            "hello" => state.send("ok", &hello_fields(&id, state.workers), &[]),
            "close" => {
                let n: Option<u64> = m.get("handle").and_then(|h| h.parse().ok());
                let removed = n.and_then(|n| state.handles.lock().ok().and_then(|mut h| h.remove(&n)));
                match removed {
                    Some(_) => state.send("ok", &[field("id", &id), field("payload", "inline")], &[]),
                    None => state.error(&id, Failure::new("request", "no such open picture")),
                }
            }
            "release" => {
                let name = m.get("shm_name").unwrap_or_default().to_string();
                let removed = state.sections.lock().ok().and_then(|mut s| s.remove(&name));
                match removed {
                    Some(_) => state.send("ok", &[field("id", &id), field("payload", "inline")], &[]),
                    None => state.error(&id, Failure::new("request", format!("no shared memory named {name}"))),
                }
            }
            "end" => {
                state.send("ok", &[field("id", &id), field("payload", "inline")], &[]);
                break;
            }
            _ => {
                if workers.send(m).is_err() {
                    break;
                }
            }
        }
    }
    if let Ok(mut out) = state.out.lock() {
        let _ = out.flush();
    }
    // Workers may still be decoding; the process ends with them.
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Row H44: `--workers=<n>` takes 1 to 16; anything else is refused.
    #[test]
    fn the_workers_argument_takes_1_to_16() {
        let of = |a: &[&str]| workers_from(a.iter().map(|s| s.to_string()));
        assert_eq!(of(&[]), Ok(3));
        assert_eq!(of(&["--workers=1"]), Ok(1));
        assert_eq!(of(&["--workers=16"]), Ok(16));
        for bad in ["--workers=0", "--workers=17", "--workers=", "--workers=two"] {
            assert!(of(&[bad]).is_err(), "{bad}");
        }
    }

    /// Row H44, row H47: rawler 0.7.2 and 0.8.0 are always inside, rawloader
    /// only with its build option.
    #[test]
    fn the_decoders_are_both_rawlers_and_the_build_option() {
        let text = decoders_text();
        assert!(text.starts_with("rawler 0.7.2, rawler08 0.8.0"), "{text}");
        assert_eq!(text == "rawler 0.7.2, rawler08 0.8.0", !cfg!(feature = "rawloader"), "{text}");
        assert_eq!(cfg!(feature = "rawloader"), text.contains("rawloader 0.37.1"), "{text}");
        assert_eq!(Decoder::ALL[0], Decoder::Rawler, "the own decoder comes first");
    }
}
