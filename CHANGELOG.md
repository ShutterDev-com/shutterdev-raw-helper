# Changelog

One section per release; each release has the tag `v<version>`.

## [0.2.0] - not released yet

Still interface 1; only additions (`INTERFACE.md` part 9):

- Request `replace`: changed sensor values, size, areas and levels into an open picture,
  checked completely first; a refused `replace` leaves the picture as it was.
- Start argument `--workers=<n>` (1 to 16, 3 without it); `hello` says `requests` and
  `workers`.
- `camera` also gives `photometric` (without decoding), `create_date` and `lens` (rawler's
  lens list).
- `develop` leaves out rawler's demosaic step for linear pictures (linear DNGs), also after
  `replace`: their default crop is now cut at the right place (0.1.0 shifted it by the active
  area's corner).
- rawler 0.8.0 is always inside beside 0.7.2 (`decoder=rawler08`; Rust 1.89 or newer). A
  request that names no decoder: a picture whose colour pattern is not 2 x 2 (Fujifilm
  X-Trans) is opened and developed by rawler 0.8.0 - rawler 0.7.2 develops such pictures about
  twice too green (for example red / green 0.49 and blue / green 0.46 where the camera's own
  preview has 1.03 and 0.97; 0.8.0: 1.02 and 0.98). A file rawler 0.7.2 does not know at all
  (for example the OM System OM-5 Mark II) is tried with rawler 0.8.0 (`open`, `camera`,
  `preview`). The answer names the decoder that worked; a request that names a decoder gets
  that one.
- `camera` of a file named by its path maps the file for reading instead of reading it whole
  (the same answer, a fraction of the reading).
- One build option (Cargo feature), off by default: `rawloader` adds rawloader 0.37.1
  (`decoder=rawloader`; `open`, `sensor`, `camera`). Two kinds, each with its own notice
  (`NOTICE.txt`, `NOTICE-WITH-RAWLOADER.txt`) and source ZIP that hold only what is inside.
- Every answer for a 2 x 2 picture rawler 0.7.2 reads is byte for byte that of 0.1.0
  (`tests/same_as_0_1_0.rs`, against 0.1.0 built from its source ZIP); the list `decoders`
  of `hello` names rawler 0.8.0 too.

## [0.1.0] - 2026-12-29

First version: reads camera RAW files with rawler 0.7.2 for another program (interface 1,
`INTERFACE.md`): the sensor data, the stored preview, the camera data, and on request the
picture developed by rawler itself into plain linear light.

Before the first release (2026-12-28): `camera` also gives the sensor's `width` and `height`
and, where known, `active_area` and `crop_area`, without decoding the picture; every answer of
a decoder names it (`decoder=rawler`), a request may name the decoder it wants, and an unknown
name is refused; `INTERFACE.md` part 8 says what stays the same from the first public beta on.
