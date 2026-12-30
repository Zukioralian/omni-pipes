use super::{write_stdout, Options};
use alloc::{string::{String, ToString}, vec::Vec};
use omni_pipes::{ansi_rgb, Rgb, Tiles};

const HELP: &str = "Usage: omni-pipes [OPTION]...
Animated pipes terminal screensaver. Press q or Ctrl+C to quit.

  -p NUM, --pipes NUM       pipe count (default 1)
      --density NUM         pipes per 1000 cells
  -t SET, --set SET         type 0-11 or name: heavy, rounded, light,
                            double, block, blocks, ascii, slash, dots,
                            circles, mixed; repeat to mix
  -t cCHARS                 custom 16-character matrix
  -c COLOR, --color COLOR   ANSI 0-255, '#ff', or truecolor '#rrggbb';
                            repeat to mix colors
      --palette NAME        gradient palette: rainbow, sunset, ocean,
                            neon, pastel, matrix, mono
      --gradient[=BOOL]     gradient color along each pipe
      --preset NAME         classic, neon, pastel, sunset, ocean,
                            matrix, mono, blocks
      --layers 1-8          depth layers, back is dimmer and slower
  -f NUM, --fps NUM         frames per second, 1-240 (default 75)
      --speed NUM           same as --fps
  -s NUM, --turn NUM        turn once per N steps on average (default 13)
      --turn-chance PCT     turn chance per step, 1-100 percent
  -r NUM, --limit NUM       clear after NUM characters (default 2000)
      --seed NUM            deterministic random seed
      --config PATH         config file, key=value lines
      --screensaver[=BOOL]  any key quits
  -R, --random[=BOOL]       random starting positions and directions
  -B, --no-bold[=BOOL]      disable bold
  -C, --no-color[=BOOL]     disable colors
  -K, --keep[=BOOL]         keep color and type when wrapping
      --no-random, --no-keep, --bold, --color, --no-gradient,
      --no-screensaver      opposite of the matching boolean option
  -h, --help                print help
  -v, --version             print version

Config is read from --config, else $XDG_CONFIG_HOME/omni-pipes/config
or ~/.config/omni-pipes/config (%APPDATA%\\omni-pipes\\config on
Windows). Keys match long option names, # starts a comment.
Command line wins, including replacing config color and set lists.

Keys: F/D speed up/down, P/O straighter/more turns, B/C/K toggle modes.";

fn decimal(s: &str) -> Option<u64> {
    if !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()) {
        s.parse().ok()
    } else {
        None
    }
}

fn color(s: &str) -> Option<Rgb> {
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 6 && hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            let v = u32::from_str_radix(hex, 16).ok()?;
            return Some([(v >> 16) as u8, (v >> 8) as u8, v as u8]);
        }
        if !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        return u8::from_str_radix(hex, 16).ok().map(ansi_rgb);
    }
    decimal(s)?.try_into().ok().map(ansi_rgb)
}

pub fn palette(name: &str) -> Option<Vec<Rgb>> {
    let stops: &[[u8; 3]] = match name {
        "rainbow" => &[[255, 0, 0], [255, 165, 0], [255, 255, 0], [0, 200, 0], [0, 120, 255], [140, 0, 255]],
        "sunset" => &[[255, 94, 58], [255, 149, 0], [255, 45, 120], [120, 40, 180]],
        "ocean" => &[[0, 90, 160], [0, 180, 200], [80, 255, 210], [0, 120, 255]],
        "neon" => &[[57, 255, 20], [0, 255, 255], [255, 0, 255], [255, 255, 0]],
        "pastel" => &[[255, 183, 197], [255, 223, 186], [186, 255, 201], [186, 225, 255], [220, 186, 255]],
        "matrix" => &[[0, 60, 0], [0, 180, 60], [140, 255, 170]],
        "mono" => &[[70, 70, 70], [200, 200, 200], [255, 255, 255]],
        _ => return None,
    };
    Some(stops.to_vec())
}

struct State {
    opt: Options,
    colors: Vec<Rgb>,
    types: Vec<Tiles>,
    custom: Vec<Tiles>,
    from_cli: bool,
    cli_colors_started: bool,
    cli_types_started: bool,
}

impl State {
    fn preset(&mut self, name: &str) -> Result<(), String> {
        let (pal, set, layers, fps) = match name {
            "classic" => (None, "heavy", 1, 75),
            "neon" => (Some("neon"), "rounded", 3, 60),
            "pastel" => (Some("pastel"), "rounded", 2, 45),
            "sunset" => (Some("sunset"), "heavy", 3, 50),
            "ocean" => (Some("ocean"), "light", 4, 40),
            "matrix" => (Some("matrix"), "ascii", 2, 55),
            "mono" => (Some("mono"), "double", 2, 40),
            "blocks" => (Some("rainbow"), "block", 2, 50),
            _ => return Err(err("unknown preset: ", name)),
        };
        self.opt.pipes.types = Tiles::named(set).into_iter().collect();
        self.types.clear();
        if self.from_cli {
            self.cli_types_started = true;
        }
        self.opt.pipes.layers = layers;
        self.opt.fps = fps;
        match pal {
            Some(p) => {
                self.opt.pipes.palette = palette(p).unwrap();
                self.opt.pipes.gradient = true;
            }
            None => {
                self.opt.pipes.gradient = false;
                self.opt.pipes.palette.clear();
                self.colors.clear();
                self.opt.pipes.colors = omni_pipes::Settings::default().colors;
                if self.from_cli {
                    self.cli_colors_started = true;
                }
            }
        }
        Ok(())
    }

    fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        let invalid = |expected: &str| {
            let mut e = String::from("invalid value \"");
            e.push_str(value);
            e.push_str("\" for ");
            e.push_str(name);
            e.push_str("; expected ");
            e.push_str(expected);
            e
        };
        match name {
            "pipes" => {
                self.opt.density = None;
                self.opt.pipes.count = decimal(value)
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|&n| (1..=10_000).contains(&n))
                    .ok_or_else(|| invalid("1..10000"))?
            }
            "density" => {
                self.opt.density = Some(
                    decimal(value)
                        .filter(|n| (1..=1000).contains(n))
                        .ok_or_else(|| invalid("1..1000"))? as u32,
                )
            }
            "fps" | "speed" => {
                self.opt.fps = decimal(value)
                    .filter(|n| (1..=240).contains(n))
                    .ok_or_else(|| invalid("1..240"))? as u32
            }
            "turn" => {
                self.opt.pipes.turn_chance = None;
                self.opt.pipes.turn_interval = decimal(value)
                    .filter(|n| (1..=1000).contains(n))
                    .ok_or_else(|| invalid("1..1000"))? as u32
            }
            "turn-chance" => {
                let pct = decimal(value)
                    .filter(|n| (1..=100).contains(n))
                    .ok_or_else(|| invalid("1..100"))?;
                self.opt.pipes.turn_chance = Some(pct as u32);
            }
            "limit" => self.opt.limit = decimal(value).ok_or_else(|| invalid("integer"))?,
            "layers" => {
                self.opt.pipes.layers = decimal(value)
                    .filter(|n| (1..=8).contains(n))
                    .ok_or_else(|| invalid("1..8"))? as u8
            }
            "seed" => self.opt.seed = Some(decimal(value).ok_or_else(|| invalid("integer"))?),
            "color" => {
                if matches!(value, "true" | "yes" | "on" | "false" | "no" | "off") {
                    self.opt.color = truthy(value).unwrap();
                } else {
                    if self.from_cli && !self.cli_colors_started {
                        self.colors.clear();
                        self.cli_colors_started = true;
                    }
                    self.colors
                        .push(color(value).ok_or_else(|| invalid("0..255, #ff or #rrggbb"))?);
                }
            }
            "set" => {
                if self.from_cli && !self.cli_types_started {
                    self.types.clear();
                    self.cli_types_started = true;
                }
                // A custom matrix is c plus 16 glyphs and may itself
                // contain commas, so it is never split as a list.
                if value.starts_with('c') && value.chars().count() == 17 {
                    self.add_type(value).map_err(|_| invalid("type"))?;
                } else {
                    for part in value.split(',') {
                        self.add_type(part.trim()).map_err(|_| invalid("type"))?;
                    }
                }
            }
            "palette" => {
                self.opt.pipes.palette =
                    palette(value).ok_or_else(|| invalid("palette name"))?;
                self.opt.pipes.gradient = true;
            }
            "preset" => self.preset(value)?,
            "gradient" => self.opt.pipes.gradient = truthy(value).ok_or_else(|| invalid("bool"))?,
            "random" => {
                self.opt.pipes.random_start = truthy(value).ok_or_else(|| invalid("bool"))?
            }
            "keep" => self.opt.pipes.keep = truthy(value).ok_or_else(|| invalid("bool"))?,
            "bold" => self.opt.bold = truthy(value).ok_or_else(|| invalid("bool"))?,
            "screensaver" => {
                self.opt.screensaver = truthy(value).ok_or_else(|| invalid("bool"))?
            }
            "no-random" => {
                self.opt.pipes.random_start = !truthy(value).ok_or_else(|| invalid("bool"))?
            }
            "no-keep" => self.opt.pipes.keep = !truthy(value).ok_or_else(|| invalid("bool"))?,
            "no-color" => self.opt.color = !truthy(value).ok_or_else(|| invalid("bool"))?,
            "no-bold" => self.opt.bold = !truthy(value).ok_or_else(|| invalid("bool"))?,
            "no-gradient" => {
                self.opt.pipes.gradient = !truthy(value).ok_or_else(|| invalid("bool"))?
            }
            "no-screensaver" => {
                self.opt.screensaver = !truthy(value).ok_or_else(|| invalid("bool"))?
            }
            _ => return Err(err("unknown option: ", name)),
        }
        Ok(())
    }

    fn add_type(&mut self, s: &str) -> Result<(), ()> {
        let tiles = if let Some(matrix) = s.strip_prefix('c') {
            if matrix.chars().count() == 16 {
                let tiles = Tiles::custom(matrix).ok_or(())?;
                self.custom.push(tiles);
                tiles
            } else {
                Tiles::named(s).ok_or(())?
            }
        } else if let Some(tiles) = Tiles::named(s) {
            tiles
        } else {
            let i = decimal(s).and_then(|n| usize::try_from(n).ok()).ok_or(())?;
            if i < 12 {
                Tiles::builtin(i).ok_or(())?
            } else {
                self.custom.get(i - 12).copied().ok_or(())?
            }
        };
        self.types.push(tiles);
        Ok(())
    }
}

fn err(prefix: &str, value: &str) -> String {
    let mut e = String::from(prefix);
    e.push_str(value);
    e
}

fn truthy(s: &str) -> Option<bool> {
    match s {
        "true" | "yes" | "on" | "1" => Some(true),
        "false" | "no" | "off" | "0" => Some(false),
        _ => None,
    }
}

fn apply_config(state: &mut State, text: &str, path: &str) -> Result<(), String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for (index, raw) in text.lines().enumerate() {
        let line_no = index + 1;
        let wrap = |message: String| {
            let mut e = String::from(path);
            e.push(':');
            crate::push_int(&mut e, line_no as u64);
            e.push_str(": ");
            e.push_str(&message);
            e
        };
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(wrap(err("bad config line: ", line)));
        };
        let key = key.trim();
        let mut value = value.trim();
        // Inline comments. A custom set may contain " #", and color values
        // start with #, so only a space before # outside set starts one.
        if key != "set" {
            if let Some(pos) = value.find(" #").or_else(|| value.find("\t#")) {
                value = value[..pos].trim_end();
            }
        }
        state.set(key, value).map_err(wrap)?;
    }
    Ok(())
}

const BOOL_OPTIONS: &[&str] = &[
    "random", "no-random", "keep", "no-keep", "no-color", "bold",
    "no-bold", "gradient", "no-gradient", "screensaver", "no-screensaver",
];
const VALUE_OPTIONS: &[&str] = &[
    "pipes", "density", "set", "color", "palette", "preset", "layers", "fps", "speed",
    "turn", "turn-chance", "limit", "seed", "config",
];

fn is_color_value(s: &str) -> bool {
    color(s).is_some() || matches!(s, "true" | "yes" | "on" | "false" | "no" | "off")
}

pub enum Preflight<'a> {
    Run(Option<&'a str>),
    Help,
    Version,
}

pub fn print_help() {
    write_stdout(HELP.as_bytes());
    write_stdout(b"\n");
}
pub fn print_version() {
    write_stdout(b"omni-pipes ");
    write_stdout(env!("CARGO_PKG_VERSION").as_bytes());
    write_stdout(b"\n");
}

/// Find help, version, and --config without reading any config file.
/// Values of other options are skipped, so `--preset --help` is a bad
/// preset value, and nothing after `--` is an option at all.
pub fn preflight<'a>(args: &[&'a str]) -> Result<Preflight<'a>, String> {
    let mut config = None;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i];
        i += 1;
        if arg == "--" {
            break;
        }
        if let Some(long) = arg.strip_prefix("--") {
            let (name, inline) = match long.split_once('=') {
                Some((n, v)) => (n, Some(v)),
                None => (long, None),
            };
            match name {
                "help" | "version" => {
                    if inline.is_some() {
                        return Err(err("--", &err(name, " takes no argument")));
                    }
                    return Ok(if name == "help" {
                        Preflight::Help
                    } else {
                        Preflight::Version
                    });
                }
                _ if BOOL_OPTIONS.contains(&name) => {}
                "color" => {
                    // --color takes a color, --color=false toggles, and a
                    // bare --color re-enables color after config no-color.
                    if inline.is_none() {
                        if let Some(next) = args.get(i) {
                            if is_color_value(next) {
                                i += 1;
                            }
                        }
                    }
                }
                _ if VALUE_OPTIONS.contains(&name) => {
                    let value = match inline {
                        Some(v) => v,
                        None => {
                            let Some(v) = args.get(i) else {
                                return Err(err("--", &err(name, " requires an argument")));
                            };
                            i += 1;
                            v
                        }
                    };
                    if name == "config" {
                        config = Some(value);
                    }
                }
                _ => return Err(err("unknown option: --", name)),
            }
            continue;
        }
        let Some(flags) = arg
            .strip_prefix('-')
            .filter(|s| !s.is_empty() && !s.starts_with('-'))
        else {
            return Err(err("unexpected argument: ", arg));
        };
        let mut chars = flags.chars();
        while let Some(flag) = chars.next() {
            match flag {
                'h' => return Ok(Preflight::Help),
                'v' => return Ok(Preflight::Version),
                'R' | 'K' | 'C' | 'B' => {}
                'p' | 't' | 'c' | 'r' | 'f' | 's' => {
                    if chars.as_str().is_empty() {
                        if args.get(i).is_none() {
                            return Err(err(
                                "-",
                                &err(&flag.to_string(), " requires an argument"),
                            ));
                        }
                        i += 1;
                    }
                    break;
                }
                _ => return Err(err("unknown option: -", &flag.to_string())),
            }
        }
    }
    Ok(Preflight::Run(config))
}

pub fn parse<'a>(
    args: impl Iterator<Item = &'a str>,
    config: Option<(&str, &str)>,
) -> Result<Option<Options>, String> {
    let mut state = State {
        opt: Options::default(),
        colors: Vec::new(),
        types: Vec::new(),
        custom: Vec::new(),
        from_cli: false,
        cli_colors_started: false,
        cli_types_started: false,
    };
    if let Some((text, path)) = config {
        apply_config(&mut state, text, path)?;
    }
    state.from_cli = true;
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        if arg == "--" {
            if args.next().is_some() {
                return Err(String::from("unexpected argument after --"));
            }
            break;
        }
        if let Some(long) = arg.strip_prefix("--") {
            let (name, inline) = match long.split_once('=') {
                Some((n, v)) => (n, Some(v)),
                None => (long, None),
            };
            match name {
                "help" | "version" => {
                    if inline.is_some() {
                        return Err(err("--", &err(name, " takes no argument")));
                    }
                    if name == "help" {
                        print_help();
                    } else {
                        print_version();
                    }
                    return Ok(None);
                }
                _ if BOOL_OPTIONS.contains(&name) => {
                    let value = match inline {
                        Some(v) => truthy(v)
                            .ok_or_else(|| err("invalid boolean value for --", name))?,
                        None => true,
                    };
                    // Route through set() so config keys and CLI flags
                    // share one meaning, including the no- forms.
                    state.set(name, if value { "true" } else { "false" })?;
                }
                "color" => {
                    let value = match inline {
                        Some(v) => Some(v),
                        None => match args.peek() {
                            Some(next) if is_color_value(next) => args.next(),
                            _ => None,
                        },
                    };
                    match value {
                        Some(v) => state.set("color", v)?,
                        None => state.opt.color = true,
                    }
                }
                _ if VALUE_OPTIONS.contains(&name) => {
                    let value = match inline {
                        Some(v) => v,
                        None => args
                            .next()
                            .ok_or_else(|| err("--", &err(name, " requires an argument")))?,
                    };
                    if name != "config" {
                        state.set(name, value)?;
                    }
                }
                _ => return Err(err("unknown option: --", name)),
            }
            continue;
        }
        let Some(flags) = arg
            .strip_prefix('-')
            .filter(|s| !s.is_empty() && !s.starts_with('-'))
        else {
            return Err(err("unexpected argument: ", arg));
        };
        let mut chars = flags.chars();
        while let Some(flag) = chars.next() {
            match flag {
                'h' => {
                    print_help();
                    return Ok(None);
                }
                'v' => {
                    print_version();
                    return Ok(None);
                }
                'R' => state.opt.pipes.random_start = true,
                'K' => state.opt.pipes.keep = true,
                'C' => state.opt.color = false,
                'B' => state.opt.bold = false,
                'p' | 't' | 'c' | 'r' | 'f' | 's' => {
                    let s = if chars.as_str().is_empty() {
                        args.next()
                            .ok_or_else(|| err("-", &err(&flag.to_string(), " requires an argument")))?
                    } else {
                        chars.as_str()
                    };
                    let name = match flag {
                        'p' => "pipes",
                        't' => "set",
                        'c' => "color",
                        'r' => "limit",
                        'f' => "fps",
                        _ => "turn",
                    };
                    state.set(name, s)?;
                    break;
                }
                _ => return Err(err("unknown option: -", &flag.to_string())),
            }
        }
    }
    if !state.colors.is_empty() {
        state.opt.pipes.colors = state.colors;
    }
    if !state.types.is_empty() {
        state.opt.pipes.types = state.types;
    }
    Ok(Some(state.opt))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ok(args: &[&str]) -> Options {
        parse(args.iter().copied(), None).unwrap().unwrap()
    }
    #[test]
    fn grouped_flags_and_attached_values() {
        let opt = ok(&["-RBCKp4", "-f", "20", "-s15", "-r0", "--"]);
        assert!(opt.pipes.random_start && opt.pipes.keep && !opt.color && !opt.bold);
        assert_eq!(
            (opt.pipes.count, opt.fps, opt.pipes.turn_interval, opt.limit),
            (4, 20, 15, 0)
        );
    }
    #[test]
    fn repeated_palette_and_custom_types() {
        let opt = ok(&["-c#fF", "-c", "0", "-t9", "-t", "c│┌ ┐┘─┐  └│┘└ ┌─", "-t12"]);
        assert_eq!(opt.pipes.colors, [ansi_rgb(255), ansi_rgb(0)]);
        assert_eq!(
            opt.pipes.types,
            [9, 2, 2].map(|i| Tiles::builtin(i).unwrap())
        );
    }
    #[test]
    fn long_options_seed_layers_preset() {
        let opt = ok(&[
            "--seed=42", "--preset", "neon", "--layers", "4", "--set", "rounded,double",
            "--color", "#12ab34", "--screensaver", "--density", "5",
        ]);
        assert_eq!(opt.seed, Some(42));
        assert_eq!(opt.pipes.layers, 4);
        assert!(opt.pipes.gradient && opt.screensaver);
        assert_eq!(opt.density, Some(5));
        assert_eq!(opt.pipes.colors, [[0x12, 0xab, 0x34]]);
        assert_eq!(opt.pipes.types.len(), 2);
    }
    #[test]
    fn config_then_cli_wins() {
        let opt = parse(
            ["--fps", "30"].into_iter(),
            Some(("# comment\npreset=ocean\nfps=40\npipes=7\n", "cfg")),
        )
        .unwrap()
        .unwrap();
        assert_eq!((opt.fps, opt.pipes.count, opt.pipes.layers), (30, 7, 4));
    }
    #[test]
    fn boolean_false_and_no_forms() {
        let opt = ok(&[
            "--screensaver=false", "--random=false", "--keep=false",
            "--gradient=false", "--no-color=false", "--no-bold=false",
        ]);
        assert!(!opt.screensaver && !opt.pipes.random_start && !opt.pipes.keep);
        assert!(!opt.pipes.gradient && opt.color && opt.bold);
        let opt = parse(
            ["--no-screensaver", "--no-random", "--no-keep", "--color", "--bold"].into_iter(),
            Some(("screensaver=true\nrandom=true\nkeep=true\nno-color=true\nno-bold=true\n", "cfg")),
        ).unwrap().unwrap();
        assert!(!opt.screensaver && !opt.pipes.random_start && !opt.pipes.keep);
        assert!(opt.color && opt.bold);
        for bad in ["--help=x", "--version=x", "--screensaver=maybe", "--unknown"] {
            assert!(parse(bad.split_whitespace(), None).is_err(), "{bad}");
        }
        assert_eq!(
            parse(["--unknown"].into_iter(), None).err().unwrap(),
            "unknown option: --unknown"
        );
    }
    #[test]
    fn preflight_help_version_and_config_position() {
        assert!(matches!(preflight(&["--config=/nonexistent", "--help"]).unwrap(), Preflight::Help));
        assert!(matches!(preflight(&["--version", "--config=/nonexistent"]).unwrap(), Preflight::Version));
        assert!(matches!(preflight(&["--", "--config=/nonexistent"]).unwrap(), Preflight::Run(None)));
        assert!(matches!(preflight(&["--config", "x", "--", "--help"]).unwrap(), Preflight::Run(Some("x"))));
        assert!(preflight(&["--preset", "--help"]).is_ok());
        assert!(matches!(preflight(&["--preset", "--help"]).unwrap(), Preflight::Run(None)));
    }
    #[test]
    fn cli_replaces_config_lists_and_density() {
        let opt = parse(
            ["--set", "heavy", "--color", "#0000ff", "-p", "3"].into_iter(),
            Some(("set=ascii\ncolor=#ff0000\ndensity=1\n", "cfg")),
        ).unwrap().unwrap();
        assert_eq!(opt.pipes.types, [Tiles::builtin(0).unwrap()]);
        assert_eq!(opt.pipes.colors, [[0, 0, 255]]);
        assert_eq!((opt.pipes.count, opt.density), (3, None));
        let opt = parse(
            ["--density", "2"].into_iter(),
            Some(("pipes=9\n", "cfg")),
        ).unwrap().unwrap();
        assert_eq!(opt.density, Some(2));
    }
    #[test]
    fn config_keys_bom_comments_and_errors() {
        let opt = parse(
            [].into_iter(),
            Some(("\u{feff}fps=30 # comment\nno-color=true\nno-bold=true\ncolor=false\n", "cfg")),
        ).unwrap().unwrap();
        assert_eq!(opt.fps, 30);
        assert!(!opt.color && !opt.bold);
        let err = parse([].into_iter(), Some(("fps=30\nnope=1\n", "my.cfg"))).err().unwrap();
        assert_eq!(err, "my.cfg:2: unknown option: nope");
        for alias in ["count=2", "type=heavy", "style=heavy", "colors=1"] {
            assert!(parse([].into_iter(), Some((alias, "cfg"))).is_err(), "{alias}");
        }
    }
    #[test]
    fn custom_set_with_comma_and_classic_clears_palette() {
        let opt = ok(&["-t", "c,┌ ┐┘─┐  └│┘└ ┌─"]);
        assert_eq!(opt.pipes.types.len(), 1);
        assert!(parse(["-t", "cあ┏ ┓┛━┓  ┗┃┛┗ ┏━"].into_iter(), None).is_err());
        assert!(parse(["-t", "c\u{301}┏ ┓┛━┓  ┗┃┛┗ ┏━"].into_iter(), None).is_err());
        let opt = ok(&["--palette", "neon", "--preset", "classic"]);
        assert!(opt.pipes.palette.is_empty() && !opt.pipes.gradient);
        let opt = ok(&["--turn-chance", "99"]);
        assert_eq!(opt.pipes.turn_chance, Some(99));
    }
    #[test]
    fn rejects_bad_options() {
        for bad in [
            "-p0", "-p10001", "-f0", "-f241", "-s0", "-r-1", "-t12", "-tc", "-c#100",
            "-c256", "-x", "-p", "-", "hello", "--layers=9", "--preset=nope",
            "--seed", "--unknown=1",
        ] {
            assert!(parse(bad.split_whitespace(), None).is_err(), "{bad}");
        }
        assert!(parse([].into_iter(), Some(("fps\n", "cfg"))).is_err());
        assert!(parse([].into_iter(), Some(("nope=1\n", "cfg"))).is_err());
    }
}
