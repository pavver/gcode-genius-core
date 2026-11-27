# Test data

## Large files

GitHub refuses files over 100 MB, so large test files are stored in parts (`<name>.part1`, `<name>.part2`).
Join them before running benchmarks or tests that use them:

```sh
testdata/join.sh
```

The script writes the joined files to `large/`, which git ignores, and checks them against `SHA256SUMS`.
Benchmarks and tests skip a file that is missing.

| File | Size | Lines | Source |
|---|---|---|---|
| `orca-klipper-qidi-q2-cyclone-filter.gcode` | 125 MB | 5 168 382 | OrcaSlicer 2.5.2, `gcode_flavor = klipper`, Qidi Q2, PLA, 1391 layers, relative E, no arcs, `TIMELAPSE_TAKE_FRAME` macro per layer, base64 thumbnail in the header |
