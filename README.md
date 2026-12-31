# shutterdev-raw-helper

A small program that reads camera RAW files for other programs. It is started by Memora HDR
and other ShutterDev programs, stays running while files are read, and gives back RAW data
only - see `INTERFACE.md` for everything it answers.

Inside is the RAW decoder **rawler** (https://github.com/dnglab/dnglab, LGPL-2.1) in two
versions, **0.7.2** and **0.8.0**, unchanged, and a thin layer that talks through the program's
standard input and output. A request that names no decoder is read by rawler 0.7.2, except a
picture whose colour pattern is not 2 x 2 (Fujifilm X-Trans) and a file rawler 0.7.2 does not
know, which rawler 0.8.0 reads (`INTERFACE.md`, part 4, "Decoders by name").

## Two kinds

| Kind | Decoders | Built with | Notice | Source ZIP |
|---|---|---|---|---|
| standard (Memora HDR and the other programs) | rawler 0.7.2, rawler 0.8.0 | no build option | `NOTICE.txt` | `shutterdev-raw-helper-<version>-source.zip` |
| with rawloader | rawler 0.7.2, rawler 0.8.0, rawloader 0.37.1 (https://github.com/pedrocr/rawloader, LGPL-2.1, asked with `decoder=rawloader`) | the build option `rawloader` | `NOTICE-WITH-RAWLOADER.txt` | `shutterdev-raw-helper-<version>-with-rawloader-source.zip` |

The build option `rawloader` is OFF by default. Each kind's notice, licence list and source
ZIP name and hold only what is inside that kind.

## Licence

GNU Lesser General Public License, version 2.1 only (`LGPL-2.1-only`) - the full text is in
`LICENSE`. You may change this program and use your changed build in place of the one that
came with a ShutterDev program: in that program's Settings, part "RAW", choose "RAW helper:
Own file" and pick your build. The programs check only the interface version
(`INTERFACE.md`), never a signature or a checksum.

## Build

You need Rust (https://rustup.rs), version 1.89 or newer (rawler 0.8.0 needs it), on Windows
10 or 11 (64 bit).
The build downloads the packages listed in `Cargo.lock` from crates.io.

In the folder of this file:

```
cargo build --release --locked
```

The program is then `target\release\shutterdev-raw-helper.exe` (the standard kind). The kind
with rawloader:

```
cargo build --release --locked --features rawloader
```

Check it:

```
cargo test
cargo clippy --all-targets -- -D warnings
target\release\shutterdev-raw-helper.exe --version
```

The last line prints `shutterdev-raw-helper 0.2.0 (interface 1; rawler 0.7.2, rawler08 0.8.0)`
(the kind with rawloader: `... (interface 1; rawler 0.7.2, rawler08 0.8.0, rawloader 0.37.1)`).
That kind is checked the same way: `cargo test --features rawloader` and
`cargo clippy --all-targets --features rawloader -- -D warnings`.

The colours of every RAW file of a sample folder against the camera's own preview, what does
not open and why, and the camera data found (about 10 minutes; the folders are named in the
test, or by `SHUTTERDEV_RAW_SAMPLE_FOLDERS`, separated by `;`):

```
cargo test --release --test samples -- --ignored --nocapture
```

Inside the Memora HDR folder (where helper 0.1.0's source ZIP lies in `installer\output`), the
test `tests\same_as_0_1_0.rs` asks this helper and helper 0.1.0 the same requests and wants the
same answers byte for byte (the one deliberate difference, the develop of a linear picture, is
checked too). Helper 0.1.0 is built first from its source ZIP (once, into the scratch folder
`target\h44-baseline` of Memora HDR, about 2 minutes), in the folder of this file:

```
powershell -NoProfile -ExecutionPolicy Bypass -File tools\baseline-0.1.0.ps1
cargo test --test same_as_0_1_0 -- --nocapture
```

Without that build the test says "SKIPPED". With `SHUTTERDEV_SAME_ALL=1` it compares every RAW
file of the test sets, not one per folder.

`Cargo.lock` pins every package to the version tested; keep it, so a build gives the same
pixels.

## The source ZIP of a release (builds without internet)

Beside every installer of a ShutterDev program lies the source ZIP of its kind of the helper:
the files of this folder as released, plus a folder `vendor` with both rawlers and every
package they need (made by `cargo vendor`), and `.cargo\config.toml`, which tells cargo to take
the packages from `vendor`. Unpacked, it builds without internet (add `--offline` to be sure):
the commands below work in the unpacked folder as they are.

- `shutterdev-raw-helper-<version>-source.zip`, the standard kind: the lines of `Cargo.toml`
  between `# BEGIN rawloader` and `# END rawloader` are taken out and `Cargo.lock` holds only
  what is left (rawloader and what only it needs are not in it), so it holds nothing of
  rawloader; `NOTICE-WITH-RAWLOADER.txt` and `src\rawloader_work.rs` are not in it.
- `shutterdev-raw-helper-<version>-with-rawloader-source.zip`, the kind with rawloader: this
  folder as it is; build it with `--features rawloader` added to the command below. Its
  licence list `RAW-HELPER-THIRD-PARTY-LICENSES.txt` lies beside it.

Both are made by Memora HDR's `installer\helper-source.ps1 -Out <folder> [-Kind rawloader]`,
which also builds each from its ZIP alone, without internet.

## The same bytes as the helper that came with a program

The helper handed out with Memora HDR is built from its source ZIP, with the same Rust version
as named in its release notes and these arguments, which keep the folders of the building PC
out of the exe and build the C runtime into it, so it needs no Microsoft runtime file
(PowerShell, in the unpacked folder of the ZIP):

```
$src = (Get-Location).Path
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
$flags = "build.rustflags=['--remap-path-prefix=$cargoHome=cargo','--remap-path-prefix=$rustupHome=rustup','--remap-path-prefix=$src=shutterdev-raw-helper','-Ctarget-feature=+crt-static','-Clink-arg=/PDBALTPATH:%_PDB%','-Clink-arg=/Brepro']"
cargo build --release --locked --target-dir target\ship --config $flags
```

For the kind with rawloader, put `--features rawloader` after `--locked`. The program is then
`target\ship\release\shutterdev-raw-helper.exe`. Built in this folder (the
repository, without `vendor`) the packages come from crates.io instead; the program works the
same, but its bytes differ from the released one in the folder names of the packages written
into it for messages after a crash.

## Releases

Every release has its own tag `v<version>` (for example `v0.1.0`) on the commit it was built
from, and the version in `Cargo.toml` says the same. A ShutterDev program names the helper
version it carries in its open-source licences; that tag stays online for at least three
years after the last copy of that program was handed out. `CHANGELOG.md` lists the releases.

## Use your own build in a ShutterDev program

1. Build it as above (or change it first - for example to try another rawler version).
2. In the program: Settings, part "RAW", "RAW helper: Own file", choose your
   `shutterdev-raw-helper.exe` (any file name is fine).
3. The line under it shows the name and version your build reports. If your build does not
   start, does not answer, or speaks another interface version, the program says so and
   offers "Use the built-in one".

An update of the program replaces only the helper that came with it; your own file and the
setting that names it are kept.

## Files

| File | What |
|---|---|
| `src/main.rs` | the requests, the workers, the decoders, the answers |
| `src/frame.rs` | one frame on the pipe |
| `src/work.rs` | what every decoder shares |
| `src/rawler_work.rs` | what is asked of rawler (once for 0.7.2, once for 0.8.0) |
| `src/rawloader_work.rs` | what is asked of rawloader (build option `rawloader`) |
| `src/replace.rs` | the checks of the request `replace` |
| `src/shm.rs` | shared memory and the few Windows calls |
| `tests/talk.rs`, `tests/h44.rs`, `tests/h47.rs` | the helper started as a program and asked; `h47.rs`: which rawler answers |
| `tests/same_as_0_1_0.rs` | the same answers as helper 0.1.0 |
| `tests/notice.rs` | each kind's notice holds the notices of exactly its decoders |
| `tests/samples.rs` | the colours of the owner's sample files against their previews (run on purpose) |
| `tools/baseline-0.1.0.ps1` | builds helper 0.1.0 from its source ZIP for that test |
| `INTERFACE.md` | the interface, for anyone who writes an asker |
| `LICENSE` | LGPL-2.1 |
| `NOTICE.txt` | the notice that goes with the standard kind, with the copyright notices of both rawlers |
| `NOTICE-WITH-RAWLOADER.txt` | the notice that goes with the kind with rawloader, also with rawloader's |
| `CHANGELOG.md` | the releases |
| `about.toml`, `deny.toml` | the licence lists of the packages (cargo-about, cargo-deny) |
