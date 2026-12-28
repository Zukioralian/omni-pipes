[Русский](README.ru.md)

# omni-pipes

![omni-pipes](docs/images/banner.svg)

Pipes crawl across your terminal and turn at random, like the old
Windows screensaver. A Rust rewrite of
[pipes.sh](https://github.com/pipeseroni/pipes.sh) with the same flags
and the same ten pipe styles, character for character.

The original is a bash script, 11 KiB, and it needs bash to run. This
one is a 21 KiB binary, 14 KiB packed with UPX. It uses 0.52% CPU at
60 FPS where the original uses 12.20% and still only reaches 54.

## Usage

```bash
omni-pipes            # defaults, q to quit
omni-pipes -p 5       # five pipes
omni-pipes -t 2       # pipe style 2
omni-pipes -f 30      # 30 frames per second
omni-pipes -h         # all flags
```

Keys while it runs: `q` quits, `B` toggles bold, `C` toggles color.

## Build

```bash
cargo build --release
./build-small.sh   # nightly build-std, plus a UPX-packed copy
```

no_std, one dependency: `libc`.

MIT.
