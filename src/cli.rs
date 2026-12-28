use super::{write_stdout, Options};
use alloc::{string::String, vec::Vec};
use omni_pipes::Tiles;

const HELP: &str = "Usage: omni-pipes [OPTION]...
Animated pipes terminal screensaver. Press q or Ctrl+C to quit.

  -p NUM        pipe count (default 1)
  -t 0-9        type (default 0); repeat to mix types
  -t cCHARS     custom 16-character matrix, directions up/right/down/left
  -c INDEX      ANSI color 0-255 or '#ff'; repeat to mix colors (1..7,0)
  -f 20-100     frames per second (default 75)
  -s 5-15       turn once per N steps on average (default 13)
  -r NUM        clear after NUM characters (default 2000; 0 disables)
  -R            random starting positions and directions
  -B            disable bold
  -C            disable colors
  -K            keep color and type when wrapping around edges
  -h            print help
  -v            print version

Keys: F/D speed up/down, P/O straighter/more turns, B/C/K toggle modes.";

fn decimal(s: &str) -> Option<u64> {
    if s.bytes().all(|c| c.is_ascii_digit()) {
        s.parse().ok()
    } else {
        None
    }
}
fn color(s: &str) -> Option<u8> {
    if let Some(hex) = s.strip_prefix('#') {
        if !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        u8::from_str_radix(hex, 16).ok()
    } else {
        decimal(s)?.try_into().ok()
    }
}

pub fn parse<'a>(mut args: impl Iterator<Item = &'a str>) -> Result<Option<Options>, String> {
    let mut opt = Options::default();
    let mut colors = Vec::new();
    let mut types = Vec::new();
    let mut custom = Vec::new();
    while let Some(arg) = args.next() {
        if arg == "--" && args.next().is_none() {
            break;
        }
        let Some(flags) = arg
            .strip_prefix('-')
            .filter(|s| !s.is_empty() && !s.starts_with('-'))
        else {
            let mut e = String::from("unexpected argument: \"");
            e.push_str(arg);
            e.push('"');
            return Err(e);
        };
        let mut chars = flags.chars();
        while let Some(flag) = chars.next() {
            match flag {
                'h' => {
                    write_stdout(HELP.as_bytes());
                    write_stdout(b"\n");
                    return Ok(None);
                }
                'v' => {
                    write_stdout(b"omni-pipes ");
                    write_stdout(env!("CARGO_PKG_VERSION").as_bytes());
                    write_stdout(b"\n");
                    return Ok(None);
                }
                'R' => opt.pipes.random_start = true,
                'K' => opt.pipes.keep = true,
                'C' => opt.color = false,
                'B' => opt.bold = false,
                'p' | 't' | 'c' | 'r' | 'f' | 's' => {
                    let s = if chars.as_str().is_empty() {
                        args.next().ok_or_else(|| {
                            let mut e = String::from("-");
                            e.push(flag);
                            e.push_str(" requires an argument");
                            e
                        })?
                    } else {
                        chars.as_str()
                    };
                    let invalid = |expected: &str| {
                        let mut e = String::from("-");
                        e.push(flag);
                        e.push_str(" invalid argument \"");
                        e.push_str(s);
                        e.push_str("\"; expected ");
                        e.push_str(expected);
                        e
                    };
                    match flag {
                        'p' => {
                            opt.pipes.count = decimal(s)
                                .and_then(|n| usize::try_from(n).ok())
                                .filter(|&n| (1..=10_000).contains(&n))
                                .ok_or_else(|| invalid("1..10000"))?
                        }
                        'r' => {
                            opt.limit = decimal(s).ok_or_else(|| invalid("non-negative integer"))?
                        }
                        'f' => {
                            opt.fps = decimal(s)
                                .filter(|n| (20..=100).contains(n))
                                .ok_or_else(|| invalid("20..100"))?
                                as u32
                        }
                        's' => {
                            opt.pipes.turn_interval = decimal(s)
                                .filter(|n| (5..=15).contains(n))
                                .ok_or_else(|| invalid("5..15"))?
                                as u32
                        }
                        'c' => colors.push(color(s).ok_or_else(|| invalid("0..255 or #00..#ff"))?),
                        't' => {
                            let tiles = if let Some(matrix) = s.strip_prefix('c') {
                                let tiles = Tiles::custom(matrix)
                                    .ok_or_else(|| invalid("16 printable characters after c"))?;
                                custom.push(tiles);
                                tiles
                            } else {
                                decimal(s)
                                    .and_then(|n| usize::try_from(n).ok())
                                    .and_then(|i| {
                                        if i < 10 {
                                            Tiles::builtin(i)
                                        } else {
                                            custom.get(i - 10).copied()
                                        }
                                    })
                                    .ok_or_else(|| invalid("type 0..9 or a custom type"))?
                            };
                            types.push(tiles);
                        }
                        _ => unreachable!(),
                    }
                    break;
                }
                _ => {
                    let mut e = String::from("unknown option: -");
                    e.push(flag);
                    return Err(e);
                }
            }
        }
    }
    if !colors.is_empty() {
        opt.pipes.colors = colors;
    }
    if !types.is_empty() {
        opt.pipes.types = types;
    }
    Ok(Some(opt))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grouped_flags_and_attached_values() {
        let opt = parse("-RBCKp4 -f 20 -s15 -r0 --".split_whitespace())
            .unwrap()
            .unwrap();
        assert!(opt.pipes.random_start && opt.pipes.keep && !opt.color && !opt.bold);
        assert_eq!(
            (opt.pipes.count, opt.fps, opt.pipes.turn_interval, opt.limit),
            (4, 20, 15, 0)
        );
    }
    #[test]
    fn repeated_palette_and_custom_types() {
        let opt = parse(["-c#fF", "-c", "0", "-t9", "-t", "c│┌ ┐┘─┐  └│┘└ ┌─", "-t10"].into_iter())
            .unwrap()
            .unwrap();
        assert_eq!(opt.pipes.colors, [255, 0]);
        assert_eq!(
            opt.pipes.types,
            [9, 2, 2].map(|i| Tiles::builtin(i).unwrap())
        );
    }
    #[test]
    fn rejects_bad_options_and_trailing_operands() {
        for bad in [
            "-p0", "-p10001", "-p+2", "-f19", "-f101", "-s4", "-s16", "-r-1", "-t10", "-tcbad", "-c#100",
            "-c256", "-c#z", "-x", "-p", "-", "hello", "-- hi",
        ] {
            assert!(parse(bad.split_whitespace()).is_err(), "{bad}");
        }
    }
}
