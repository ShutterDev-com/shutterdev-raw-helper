# shutterdev-raw-helper - the interface

Interface version: **1**. Helper version: 0.2.0. Decoders inside: rawler 0.7.2 and rawler 0.8.0
(always); rawloader 0.37.1 as a build option that is off by default (`rawloader`).

This text describes how a program (the "asker") talks to the RAW helper. It is enough to
write an asker in any language without reading the helper's code. Memora HDR has its own
reading of it (`hdr_io::raw_helper`); other programs can write theirs.

## 1. What the helper is

- A program of its own (`shutterdev-raw-helper.exe` on Windows), licensed LGPL-2.1-only.
- It reads camera RAW files with rawler (two versions, part 4 "Decoders by name") and gives
  back RAW data only: sensor values, sizes,
  levels, the colour-filter pattern, matrices, the white balance as shot, camera data, the
  stored preview, and on request the picture as rawler itself develops it into plain linear
  light. It applies no look of any asker: no curves, no profiles, no highlight compression,
  no HDR.
- The asker starts it once and keeps it running while files are read. It works on up to
  three requests at the same time, or on as many as the start argument `--workers=<n>` says
  (part 2).
- A broken file, or a panic inside the decoder, is an answer in words (`error`), never the
  end of the helper.
- The helper only reads the files it is given (it opens them for reading, or takes their
  bytes). It never writes, moves or deletes a file.
- An asker must check only the interface version (part 4, `hello`). It must never refuse a
  helper because of its signature, checksum or file name: the user has the right to put a
  changed helper in its place (LGPL-2.1, section 6).

## 2. Starting and ending

- Start the helper by its full path, without a shell, with its standard input and its
  standard output as pipes. Its standard error may be thrown away (it writes at most a line
  per caught panic there).
- On Windows, start it without a window (CREATE_NO_WINDOW) and put it into a job object
  with JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, so it ends together with the asker also when the
  asker crashes.
- The helper ends when its standard input ends (the asker closed the pipe or ended), after
  the request `end`, or when the asker ends it.
- Started by hand in a console, the helper prints one line and ends with exit code 2.
  `shutterdev-raw-helper --version` prints its name, version, interface version and decoders.
- Start argument `--workers=<n>` (helper 0.2.0): how many requests are worked on at the same
  time, 1 to 16; 3 without it. `hello` says the number (`workers=`). Every worker that
  develops a 33 megapixel picture needs about 1 GB of memory. A number outside 1 to 16, or no
  number, is a mistake of the asker: the helper writes one line to its standard error and ends
  at once with exit code 2, before it reads a frame. An older helper ignores the argument.

## 3. Frames

Every message, in both directions, is one frame:

| Bytes | What |
|---|---|
| 4 | the letters `SRH1` |
| 4 | the length H of the head, an unsigned number, little-endian; at most 1 MiB (1048576) |
| H | the head: UTF-8 text, lines separated by a line feed (byte 10) |
| 8 | the length P of the payload, an unsigned number, little-endian |
| P | the payload: bytes |

- The head's first line is the message name (`hello`, `open`, ..., `ok`, `error`). Every
  further line is `key=value`; the key is everything before the first `=`. A value never
  holds a line break (a writer turns line breaks into spaces). Unknown keys are ignored.
- Numbers in values are decimal text. Decimal numbers with a fraction use a dot; floating
  point values are written so that reading them back gives the same number ("NaN" for "not
  a number"). A list is separated by single spaces.
- Every request carries `id=<number>`; its answer carries the same `id`. Answers may come
  in another order than the requests. A request sent with `id=0` gets an answer with
  `id=0`, which the asker may ignore.
- The helper takes payloads up to 2 GiB from the asker. A broken frame (wrong letters, a
  head longer than 1 MiB) makes the helper send one `error` with `id=0` and end.

## 4. Requests

Every request may carry `transfer=pipe` (the default) or `transfer=shm` (part 5): how a big
payload comes back.

A request that names a RAW file gives it as either

- `source=path` and `path=<the file's path>` (UTF-8), or
- `source=bytes` with the file's bytes as the payload.

### hello

Asks what the helper is. Answer `ok` with:

| Key | Value |
|---|---|
| `interface` | `1` - the interface version. An asker refuses any other. |
| `helper` | `shutterdev-raw-helper` (a changed helper may say another name) |
| `version` | the helper's version, for example `0.2.0` |
| `decoders` | the decoders inside and their versions, for example `rawler 0.7.2, rawler08 0.8.0` |
| `transfers` | `pipe shm` on Windows, `pipe` elsewhere |
| `requests` | (helper 0.2.0) the names of all requests the helper knows, for example `hello open sensor develop preview camera replace close release end`. Missing: helper 0.1.0, whose requests are these without `replace` |
| `workers` | (helper 0.2.0) how many requests it works on at the same time (part 2) |

An older helper answers a request it does not know with `error` and `stage=request`. An asker
that needs a newer request looks at `requests` first and says in words what is missing; it
never refuses a helper for its version alone.

### Decoders by name

Room for more decoders, made firm in interface 1 already:

- Every answer that comes from a decoder - `ok` and `error` of `open`, `sensor`, `develop`,
  `preview`, `camera` and `replace` - names it: `decoder=rawler`. (An `error` with
  `stage=request` does not: no decoder was asked.)
- Every one of these requests may carry `decoder=<name>`. A request that names a decoder gets
  exactly that one. A name the helper does not have gives `error` with `stage=request` (the
  message names the decoders it has) - never silently another decoder.
- Without `decoder=` the helper chooses (helper 0.2.0, row H47 of Memora HDR), and the answer
  names the decoder that worked:
  - `open`: rawler 0.7.2 opens the file. When the picture's colour pattern is not 2 x 2
    (`cfa_size` other than `2 2`: Fujifilm's X-Trans, 6 x 6), rawler 0.8.0 opens it instead
    and develops it later (rawler 0.7.2 develops such a picture about twice too green). A file
    rawler 0.7.2 does not know at all (`stage=decoder`, for example an OM System OM-5 Mark II
    `.ORI`) is tried with rawler 0.8.0. When rawler 0.8.0 fails too, the answer is rawler
    0.7.2's, as before.
  - `camera`: rawler 0.7.2's answer; a file it does not know at all is tried with rawler 0.8.0.
    (The camera data of an X-Trans file stay rawler 0.7.2's: only its colours were wrong.)
  - `preview`: rawler 0.7.2's; when it finds no preview or does not know the file, rawler
    0.8.0 is asked; when that finds none either, the answer is rawler 0.7.2's.
  - Every picture with a 2 x 2 pattern that rawler 0.7.2 reads is answered exactly as before
    (byte for byte as helper 0.1.0).
- `hello` lists the decoders inside in `decoders`; the name in `decoder=` is the part before
  the version. Since helper 0.2.0 both rawlers are always inside: `rawler 0.7.2, rawler08
  0.8.0`. The source has one build option (Cargo feature), off by default, which adds one
  decoder; a helper built with it says `rawler 0.7.2, rawler08 0.8.0, rawloader 0.37.1`:

| Name | Decoder | Inside | Requests |
|---|---|---|---|
| `rawler` | rawler 0.7.2 | always | all |
| `rawler08` | rawler 0.8.0 | always (helper 0.2.0) | all |
| `rawloader` | rawloader 0.37.1 | build option `rawloader` | `open`, `sensor`, `camera` |

- The names `rawler08` and `rawloader` are fixed and stay: a program may send them for every
  file.

- A request on an open picture (`sensor`, `develop`, `replace`) is answered by the decoder that
  opened it; a `decoder=` with another name gives `error` with `stage=request`. A request a
  decoder does not offer (`develop`, `replace` and `preview` with rawloader) gives `error` with
  `stage=request` that names the decoder.
- rawloader's `open` gives the keys below with the same meaning, except: `bits`,
  `active_area` and `color_matrix.*` are missing (rawloader does not know them);
  `white_levels` has one number per value of a pixel; rawloader's one black level per colour
  is laid out as a black pattern of the colour-filter pattern's size (each place has the
  black of its colour), or one per value for three or four values per pixel; `crop_area` is
  rawloader's crops. Its `camera` gives `make`, `model`, `orientation`, `width`, `height`,
  `crop_area` and `photometric` only. Its errors: `stage=decoder` when rawloader says it
  found no decoder or camera ("Couldn't find"), else `stage=read`.

### open

Decodes the sensor data of a RAW file (`source`). The picture stays in the helper under a
number (a "handle") until `close`, or until `develop` with `close=yes`. At most 16 pictures
are open at the same time. Answer `ok` with:

| Key | Value |
|---|---|
| `handle` | the number for `sensor`, `develop` and `close` |
| `make`, `model` | as the file says |
| `clean_make`, `clean_model` | as rawler's camera list names them |
| `width`, `height` | the sensor data's size in pixels (the whole sensor, before any crop) |
| `cpp` | values per pixel (1 for a colour-filter sensor) |
| `bits` | bits per sensor value |
| `photometric` | `cfa` (a colour-filter sensor), `linear` (already three colours per pixel: a linear DNG) or `black_is_zero` (monochrome) |
| `cfa` | with `cfa` only: the pattern by colours, for example `RGGB` |
| `cfa_size` | with `cfa` only: width and height of the repeating pattern |
| `data` | `integer` (16-bit values) or `float` (32-bit floating point: an HDR merge) |
| `white_levels` | the white level of each colour, a list of whole numbers |
| `black_levels` | the black level of each place of the black pattern, a list of fractions `n/d` |
| `black_pattern` | width, height and values per pixel of the black pattern |
| `wb_as_shot` | the white balance as shot: four multipliers (red, green, blue, fourth colour; "NaN" where none) |
| `xyz_to_cam` | the XYZ-to-camera matrix, 12 numbers by rows (4 rows of 3) |
| `color_matrix.<illuminant>` | the colour matrices the file holds, by illuminant (`D65`, `A`, ...), as numbers by rows |
| `active_area` | if known: left, top, width, height of the area that holds picture |
| `crop_area` | if known: left, top, width, height of the default crop |
| `orientation` | how the picture is to be turned, as an EXIF orientation number (1 to 8) |

### sensor

`handle=<n>`. The sensor values themselves. Answer `ok` with `width`, `height`, `cpp`,
`sample` (`u16` or `f32`) and the values as the payload, little-endian, row by row:
`width * height * cpp` values.

### develop

`handle=<n>`. The picture as rawler itself develops it, into plain linear light. rawler's
own steps in this order: black level off and scaled to the white level, demosaic, cut to the
active area, white balance, camera colours to linear sRGB primaries, cut to the default
crop. Its last step, the sRGB curve, is NOT done: the values stay linear.

For a linear picture (`photometric=linear`: three values per pixel, a linear DNG) the
demosaic step is left out too (helper 0.2.0), also after `replace`. It has nothing to do there,
and while it stood in the list rawler counted the default crop from the active area's corner
although no active area was cut: helper 0.1.0 gave such a picture shifted by the active area's
corner (or, without an active area, cut at the top left). The develop of every other picture
is unchanged.

| Key of the request | Value |
|---|---|
| `wb` | optional: four multipliers used in place of the file's own white balance |
| `keep_highlights` | `yes`: before the develop the white level is set to the largest number (4294967295), so white balance and colour matrix never clip a value on the way; the asker scales back itself (part 6). Else rawler's own white level is used. |
| `close` | `yes`: the picture is closed when it is developed (its memory is free before the answer is sent) |

The picture's own values are put back after the develop; the same handle can be developed
again with other values (unless `close=yes`).

Answer `ok` with `kind` (`three`: three values per pixel, `mono`: one, `four`: four),
`width`, `height` (after the crops), `sample=f32` and the values as the payload: 32-bit
floating point, little-endian, row by row, `width * height * values per pixel` numbers.

### preview

`source=...`. The preview the camera stored in the file; when there is none, a full-size
picture stored in the file (rawler's `extract_preview_pixels`). Answer `ok` with `pixel`,
`width`, `height` and the pixels as the payload, row by row, little-endian:

| `pixel` | values per pixel |
|---|---|
| `l8`, `la8`, `rgb8`, `rgba8` | 1, 2, 3, 4 bytes |
| `l16`, `la16`, `rgb16`, `rgba16` | 1, 2, 3, 4 values of 16 bits |
| `rgb32f`, `rgba32f` | 3, 4 values of 32-bit floating point |

A file that holds neither gives `error` with `stage=preview`.

### camera

`source=...`. The camera data rawler knows of the file. Answer `ok` with `make`, `model`
and, where known: `exposure_time`, `fnumber`, `exposure_bias`, `focal_length` (fractions
`n/d`), `iso_speed_ratings`, `iso_speed`, `date_time_original`, `offset_time_original`,
`sub_sec_time_original`, `lens_make`, `lens_model`, `orientation`, `rating`.

Also, WITHOUT decoding the picture (added in helper 0.1.0 before its first release):

| Key | Value |
|---|---|
| `width`, `height` | the same meaning and the same numbers as in `open`: the whole sensor |
| `active_area` | if known: as in `open` |
| `crop_area` | if known: as in `open` |

For a DNG the helper reads these from the size tags of the file's raw part (ImageWidth,
ImageLength, ActiveArea, DefaultCropOrigin and DefaultCropSize); for every other kind it asks
rawler for the picture without its pixels. When the size cannot be found, or the decoder
panics on the way, only these keys are missing; the other camera data still come.

Added in helper 0.2.0 (a missing key means "unknown"):

| Key | Value |
|---|---|
| `photometric` | as in `open` (`cfa`, `linear`, `black_is_zero`), without decoding: for a DNG from the PhotometricInterpretation tag of its raw part, else from rawler's picture without pixels. Missing together with the size keys |
| `create_date` | the file's CreateDate as it stands (for example `2026:12:30 10:11:12`), used when the picture's own date is missing |

(Helper 0.2.0, row H47: for `source=path` the file is mapped for reading, so only the parts
the decoder reads come from the disk; the answer is the same as before.)
| `lens` | the lens from rawler's own lens list, as `<make> <model>`; `lens_make` and `lens_model` stay as they were |

### replace

(helper 0.2.0) `handle=<n>`. Puts changed sensor values, size, areas and levels into an open
picture, for example a linear DNG whose tone steps the asker undid and which it made smaller.
A following `develop` develops the new values. Everything else of the picture stays:
`photometric`, the colour-filter pattern, the matrices, the white balance, the orientation.

| Key of the request | Value |
|---|---|
| `width`, `height` | the new size in pixels (needed) |
| `sample` | `u16` or `f32`: the payload's values (needed) |
| `cpp` | optional; if given, it must be the picture's own values per pixel (they cannot change) |
| `white_levels` | optional: 1 to 4 whole numbers; else the picture's own stay |
| `black_levels` | optional: fractions `n/d` (or whole numbers), as many as the black pattern has places; else the picture's own stay |
| `black_pattern` | optional, with `black_levels`: width, height (1 to 64 each) and values per pixel (the picture's own) |
| `active_area`, `crop_area` | optional: left, top, width, height inside the new size, or `none` (no such area). Without the key the picture's own area stays - if it does not fit into the new size, the request is refused |

The payload holds the new values, little-endian, row by row: exactly
`width * height * values per pixel` values of 2 (`u16`) or 4 (`f32`) bytes.

Everything in the request is checked before the picture is touched; a refused `replace`
(`error` with `stage=request` and the reason in words) leaves the open picture exactly as it
was. Refused are: a payload of another length, a size of 0 or one that overflows, another
`cpp`, an unknown `sample`, an area outside the new size or of no size, a black level divided
by zero, a black pattern that does not fit, and any white level at or below a black level (the
develop divides by their difference; checked whenever levels are given). The masked areas of
the old sensor are forgotten when the size changes.

Answer `ok` with `handle` and the same keys as `open`, for the picture as it is now.

### close

`handle=<n>`. The picture is closed. Answer `ok`, or `error` when no such picture is open.

### release

`shm_name=<name>`. The asker has read an answer in shared memory and no longer maps it;
the helper lets the section go. Answer `ok`.

### end

The helper answers `ok` and ends.

## 5. How a payload comes back (transfer)

Every `ok` answer carries `payload=inline` or `payload=shm`.

- `payload=inline`: the payload follows the head in the same frame.
- `payload=shm` (only when the request said `transfer=shm`, only on Windows, never for an
  empty payload): the frame's own payload is empty. The answer names a section of shared
  memory, `shm_name=Local\shutterdev-raw-helper-<process>-<number>`, and its size in bytes,
  `shm_size=<n>`. The asker opens it (OpenFileMappingW with read access), maps it for
  reading, reads it, unmaps it, closes it and then sends `release` with that name. The helper
  has already let go of its own copy. At most 32 sections wait for their `release`; then a
  request with `transfer=shm` gets an `error`.

An asker checks every size before it asks for memory: the payload of `develop`, `preview`
and `sensor` must be exactly `width * height * values per pixel * bytes per value`, and the
sizes must be ones it is willing to hold. An answer that does not fit is not read (its bytes
are passed over); the asker should then end the helper and start a new one.

## 6. Errors

An answer `error` carries `stage` and `message` (one line, the decoder's own words):

| `stage` | Meaning |
|---|---|
| `source` | the file could not be read |
| `decoder` | no decoder knows the file |
| `read` | the decoder could not read the sensor data |
| `develop` | the develop failed |
| `preview` | the file holds no stored preview |
| `panic` | the decoder panicked on this file (caught; the helper goes on) |
| `request` | the request itself was wrong (unknown name, no handle, too many open pictures, ...) |

## 7. What an asker does itself (an example: Memora HDR)

The helper gives RAW data; the look is the asker's. Memora HDR, for instance:

- chooses ONE white balance for a series (the middle exposure's as shot) and gives it with
  `wb=` to every picture;
- refuses `photometric=linear` and `data=float` files before any develop;
- develops with `keep_highlights=yes` and scales back so the sensor's white is 1.0:
  every value times `(4294967295 - black) / (white - black)`, where `white` is the first of
  `white_levels` and `black` the first of `black_levels` as a 32-bit floating point division
  `n / d`;
- then compresses the highlights its own way.

## 8. What stays

From the first public beta on (the first helper handed out to anyone outside ShutterDev),
interface 1 only gets ADDITIONAL keys and ADDITIONAL requests. Nothing is removed, and no key,
value or request changes its meaning. An asker written for interface 1 therefore keeps working
with every later helper that says `interface=1`, as long as it ignores keys it does not know
(part 3). Anything else - a key removed or renamed, a meaning changed, a frame changed - is
interface 2, and `hello` then says `interface=2`.

## 9. Changes

- Interface 1 (helper 0.1.0, 2026-12-26): first version.
- Interface 1, still before its first release (2026-12-28): `camera`
  also gives `width`, `height`, `active_area` and `crop_area` without decoding; every answer
  of a decoder names it (`decoder=rawler`), and a request may ask for a decoder by name (part
  4, "Decoders by name"); part 8 "What stays".
- Interface 1, helper 0.2.0 (2026-12-30, Memora HDR row H44), only additions: the request
  `replace`; the start argument `--workers=<n>`; in `hello` the keys `requests` and `workers`;
  in `camera` the keys `photometric`, `create_date` and `lens`; the decoders `rawler08`
  (rawler 0.8.0) and `rawloader` (rawloader 0.37.1) as build options that are off by default;
  `develop` leaves out the demosaic step for linear pictures, which repairs their default
  crop.
- Interface 1, helper 0.2.0 (2026-12-30, Memora HDR row H47): rawler 0.8.0 is always inside
  (no build option any more; `decoders` always lists it); without `decoder=` the helper
  chooses rawler 0.8.0 for a picture whose colour pattern is not 2 x 2 and for a file rawler
  0.7.2 does not know (part 4, "Decoders by name"). Two kinds of the helper: the standard one
  and the one with the build option `rawloader`, each with its own notice and source ZIP.
  Every answer for a 2 x 2 picture rawler 0.7.2 reads is byte for byte that of helper 0.1.0
  (its test `tests\same_as_0_1_0.rs`); X-Trans pictures and files rawler 0.7.2 does not know
  are answered by rawler 0.8.0 (`tests\h47.rs`).
