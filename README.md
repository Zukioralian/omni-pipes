[Русский](README.ru.md)

# omni-pipes

![omni-pipes](docs/images/banner.svg)

Pipes crawl across your terminal and turn at random, like the old
Windows screensaver. A Rust rewrite of
[pipes.sh](https://github.com/pipeseroni/pipes.sh). The original flags
and ten pipe styles work as before, character for character. Version
0.2.0 adds named pipe sets, truecolor gradients, depth layers, seeds,
presets, a config file, and a screensaver mode.

The original is a bash script, 11 KiB, and it needs bash to run. This
one is a single binary, 37 KiB built small. It uses a fraction of the
CPU the script needs at the same frame rate.

## Usage

```bash
omni-pipes                          # defaults, q to quit
omni-pipes -p 5                     # five pipes
omni-pipes --preset neon -p 9       # rounded pipes, gradient, 3 layers
omni-pipes --set block,rounded      # mix pipe sets by name
omni-pipes --palette sunset --gradient
omni-pipes --layers 4 --density 4   # depth, pipes per 1000 cells
omni-pipes --seed 42                # same picture every run
omni-pipes --screensaver            # any key quits
omni-pipes -h                       # all flags
```

Pipe sets: `heavy`, `rounded`, `light`, `double`, `block`, `blocks`,
`ascii`, `slash`, `dots`, `circles`, `mixed`, or numbers 0-11. Repeat
`-t` to mix. Colors take ANSI numbers, `#ff`, or truecolor `#rrggbb`.
Gradient palettes: `rainbow`, `sunset`, `ocean`, `neon`, `pastel`,
`matrix`, `mono`. Presets combine set, palette, layers, and speed:
`classic`, `neon`, `pastel`, `sunset`, `ocean`, `matrix`, `mono`,
`blocks`. Back layers move slower and draw dimmer, 40% brightness at
the back and 100% in front, so front pipes cross over them. With
fewer pipes than layers, pipes fill from the front. Gradients run
through the palette and back, with no jump at the end. A custom set
is `c` plus 16 glyphs and may contain commas; wide and combining
glyphs are rejected because they would break the grid.

Speed is `--fps` from 1 to 240. Turn rate is `--turn N`, one turn per
N steps on average, or `--turn-chance PCT`, a real percent per step.
Boolean options take an optional value, `--screensaver=false`, and
have opposite forms: `--no-screensaver`, `--no-random`, `--no-keep`,
`--bold`, `--color`, `--no-gradient`. `--density` recounts pipes when
the terminal is resized.

## Config

Without `--config`, the file is `$XDG_CONFIG_HOME/omni-pipes/config`,
or `~/.config/omni-pipes/config`. On Windows it is
`%APPDATA%\omni-pipes\config`. One `key=value` per line, keys match
long option names, `#` starts a comment. Command line values win over
the file. For color and set lists the first command line value
replaces the config list instead of extending it. An explicit `-p`
also beats config density. Errors name the file and line. `--help`
and `--version` work even when the config is broken.

```ini
preset=neon
pipes=9
layers=3
fps=60
seed=42
```

Keys while it runs: `q` quits, `F` and `D` change speed, `P` and `O`
change turn rate, `B`, `C`, and `K` toggle bold, color, and keeping
style at the edges. Ctrl+Z suspends on Linux. In screensaver mode any
key quits.

## Build

```bash
cargo build --release
./build-small.sh   # nightly build-std, plus a UPX-packed copy
```

no_std, one dependency: `libc`. Linux and Windows.

MIT.
