# AGENTS.md

Guidance for coding agents (Claude Code, Gemini / Antigravity, Codex, …) working in this repository.
`CLAUDE.md` and `GEMINI.md` only import this file.

G-code Genius Core is the new G-code engine of G-code Genius, written from scratch in Rust (edition 2024 workspace).
It parses, validates, formats and simulates G-code for many controllers, and it must serve a VS Code extension, a standalone application and extensions for other editors alike.
The existing JS extension in the parent directory (`../`) and its old Rust crates are not changed from here; the extension will later switch to this core.

## Language rules

- Talk to the user in **Ukrainian**.
- Documentation (`*.md`) and code comments are in **English**.
- Keep every Rust source file at most 500 lines; extract focused modules or test files when needed.
- **Messages the user sees** (diagnostics, quick-fix titles, hover text, setting descriptions) are a message key, arguments and an English fallback, never a ready-made sentence, so that frontends can translate them.
- **Logs are always English and are never translated.**
  This is deliberate: when a user reports a problem from any locale, their logs can be read without translation.
- Data in the G-code database (titles, descriptions, notes) is English.

## Project rules (adopted from TickNode)

These rules apply to new and changed code.

### Formatting

- In Markdown files, every sentence is on its own line.
- Files are referenced with relative paths.

### Rust

- No `.unwrap()` or `.expect()` in non-test code.
- Run `cargo clippy --all-targets` on the changed crates before committing; changed code must be warning-free.
- Run `cargo fmt --all` with the standard rustfmt settings (no `rustfmt.toml`) before committing; `cargo fmt --all --check` must pass.
- When formatting pushes a file over 500 lines, split it into focused modules; never change formatting rules to stay under the limit.

### Releases

- Before every release (version bump, tag or published package), run a ub-mode pass over the changes since the previous release: the reduced principles First Make it Work, Then Make it Right, Follow Practice (Claude Code: the `ub-mode` skill).
- The pass includes the unclebob metrics tools (`crapper`, `dryer`, `mutator`, run one crate at a time; results in `.metrics/`) and the 500-line limit for every Rust file.
- Fix or explicitly accept every finding before releasing.

### Git

- Conventional Commits in English (`feat(db): ...`, `fix(syntax): ...`).
- No automated or AI signatures in commit messages.
- Commit messages, PR descriptions and tags never mention AI assistants or agents (Claude, Codex, Gemini/Antigravity, …): no `Co-Authored-By` trailers, "generated with" lines or similar.
  Existing commits stay as they are.

## Commands

```bash
cargo build
cargo test                                   # every crate
cargo test -p gcode-db                       # the database: loading, inheritance, per-firmware checks

# Regenerate firmware data from official sources (downloads are cached in crates/gcode-db-import/.cache)
cargo run -p gcode-db-import -- all          # or: marlin klipper reprapfirmware smoothieware linuxcnc grbl
GCODE_DB_OFFLINE=1 cargo run -p gcode-db-import -- all   # use only the cache

# Load and edit benchmark on the large test file (see testdata/README.md)
cargo run --release -p gcode-document --example bench
```

## Architecture in brief

### Crates

- `gcode-db` — the layered G-code database: `data/base` → `data/dialects/<id>` → `data/firmware/<id>`, in RON, embedded at build time; `Database::resolve` merges a firmware with everything it inherits.
  See [crates/gcode-db/README.md](crates/gcode-db/README.md).
- `gcode-db-import` — importers that generate `commands.ron` and `codes.ron` from official documentation and firmware source code.
- `gcode-syntax` — the tokenizer: `Rules` compiled from a resolved dialect, compact 12-byte tokens, `TokenChunk` with the tokens of a run of lines in flat arrays (the unit of parallel and incremental lexing).
- `gcode-machine` — the sequential pass from tokens to toolpath: machine state, line execution by the dialect's rules, arcs, and a `Page` of 16-byte segments per chunk.
- `gcode-document` — the document in chunks of about 256 KB: progressive `load` (lexing on worker threads, pages handed out every 100 ms), `Loader` for single-threaded hosts, and `Document::edit`, which re-lexes the touched chunks and reruns pages until the machine state is unchanged.

Planned: semantics and diagnostics, formatting, and LSP and wasm frontends.
The main goal is the visualization: open a large file fast, show it while it loads, and update the toolpath incrementally on edits; formatting and fixes come second.

### Invariants that are easy to break

- **Fixes and formatting never change machine behaviour.**
  Every rewrite must keep the executed instruction stream identical for the selected dialect.
  Splitting a line is safe only where the dialect says so (`commands_per_line.split_is_safe`); for example, Marlin treats a second command on a line as a parameter, and on CNC controllers the order of execution differs from the written order.
- Generated files (`commands.ron`, `codes.ron`) are never edited by hand: corrections go into `overrides.ron` of the same layer, or into the importer.
- Every layer built from source code or official documentation records in `verified:` what was checked, against which firmware version, which files, the exact commit and the date; a test enforces this.
  When you check or change firmware behaviour, update that entry (see [crates/gcode-db/README.md](crates/gcode-db/README.md)).
- Behaviour in the database is taken from the firmware's parser source or official documentation, never from memory; pin exact commits, not branch names.
- Values in a child layer replace or merge into the parent's (`Option::None` keeps the parent value, maps merge by key, commands by code, parameters by name); `unsupported: true` removes an inherited command or parameter, `replace: true` drops the inherited definition.
- Incremental results must equal a full reparse: `crates/gcode-document/tests/document.rs` checks hundreds of random edits per dialect against a fresh document and against a renderer that only sees `PageOp`s.
  Machine state that is compared to stop an edit must not carry history that the firmware forgets (E is kept logical, so `G92 E0` ends the effect of an edit).
- The database is read only by this core and written only by the importers or by hand-curated layer files; it has no compatibility promise to outside readers.
