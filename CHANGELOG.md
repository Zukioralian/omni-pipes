# Changelog

## 0.2.1 - 2026-12-31

Renamed from omni-pipes to rustpipes. The binary, the crate, and the
config directory all carry the new name now, so an old config at
`~/.config/omni-pipes/config` needs a move to
`~/.config/rustpipes/config`. Flags and presets did not change.

## 0.2.0

Named pipe sets: heavy, rounded, light, double, block, blocks, ascii,
slash, dots, circles, mixed. Types 10 and 11 are new block sets.
Truecolor output, `#rrggbb` colors, gradient color along each pipe,
and seven gradient palettes. Depth layers from 1 to 8: back layers
move slower, draw dimmer, and front pipes cross over them. Density in
pipes per 1000 cells, FPS from 1 to 240, turn chance in percent.
Deterministic `--seed`. Screensaver mode where any key quits. Config
file with `key=value` lines and eight presets. Long options for every
flag. Original short flags and the ten original styles keep working.

## 0.1.0

First release. Rust rewrite of pipes.sh with the same flags and ten
pipe styles, Linux and Windows, no_std with one dependency.
