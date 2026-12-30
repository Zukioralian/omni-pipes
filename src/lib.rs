//! A frame is a sequence of paint operations. At crossings the last one wins.
#![no_std]
extern crate alloc;
#[cfg(test)]
extern crate std;
use alloc::{vec, vec::Vec};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tiles([char; 12]);

impl Tiles {
    // Three exits per heading (up, right, down, left): straight, right, left.
    pub fn builtin(index: usize) -> Option<Self> {
        let rows = [
            "┃┏┓━┓┛┃┛┗━┗┏",
            "│╭╮─╮╯│╯╰─╰╭",
            "│┌┐─┐┘│┘└─└┌",
            "║╔╗═╗╝║╝╚═╚╔",
            "|++-++|++-++",
            r"|/\-\/|/\-\/",
            "............",
            ".oo.oo.oo.oo",
            r"-\/|/\-\/|/\",
            "╿┍┑╼┒┚╽┙┕╾┖┎",
            "████████████",
            "▐▛▜▐▜▟▐▟▙▐▙▛",
        ];
        let mut chars = rows.get(index)?.chars();
        Some(Self(core::array::from_fn(|_| chars.next().unwrap())))
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::builtin(match name {
            "heavy" | "thick" => 0,
            "rounded" | "round" => 1,
            "light" | "thin" => 2,
            "double" => 3,
            "ascii" => 4,
            "slash" => 5,
            "dots" => 6,
            "circles" => 7,
            "block" => 10,
            "blocks" => 11,
            "mixed" => 9,
            _ => return None,
        })
    }

    pub fn custom(s: &str) -> Option<Self> {
        let mut table = [' '; 16];
        let mut chars = s.chars();
        for slot in &mut table {
            *slot = chars.next().filter(|&c| valid_glyph(c))?;
        }
        if chars.next().is_some() {
            return None;
        }
        // Custom input is a 4x4 matrix indexed by incoming and outgoing heading.
        Some(Self(
            [0, 1, 3, 5, 6, 4, 10, 11, 9, 15, 12, 14].map(|i| table[i]),
        ))
    }
}

fn valid_glyph(c: char) -> bool {
    // One terminal cell only. Wide and combining glyphs would shift every
    // following paint operation, so reject the common ranges for both.
    let n = c as u32;
    !c.is_control()
        && !matches!(n,
            0x0300..=0x036f | 0x0483..=0x0489 | 0x0591..=0x05bd | 0x0610..=0x061a
            | 0x064b..=0x065f | 0x0670 | 0x06d6..=0x06dc | 0x0e31 | 0x0e34..=0x0e3a
            | 0x0e47..=0x0e4e | 0x1ab0..=0x1aff | 0x1dc0..=0x1dff | 0x200c..=0x200f
            | 0x202a..=0x202e | 0x2060..=0x2064 | 0x20d0..=0x20ff | 0x3099..=0x309a
            | 0xfe00..=0xfe0f | 0xfe20..=0xfe2f | 0xfeff
            | 0x1100..=0x115f | 0x2329..=0x232a | 0x2e80..=0x303e | 0x3041..=0x33ff
            | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xa000..=0xa4cf | 0xac00..=0xd7a3
            | 0xf900..=0xfaff | 0xfe10..=0xfe19 | 0xfe30..=0xfe6f | 0xff00..=0xff60
            | 0xffe0..=0xffe6 | 0x16fe0..=0x16fe4 | 0x17000..=0x187f7
            | 0x18800..=0x18cd5 | 0x1b000..=0x1b152 | 0x1f000..=0x1f64f
            | 0x1f900..=0x1f9ff | 0x20000..=0x2fffd
            | 0x30000..=0x3fffd)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
}

pub type Rgb = [u8; 3];

pub fn ansi_rgb(index: u8) -> Rgb {
    const BASE: [Rgb; 16] = [
        [0, 0, 0], [205, 0, 0], [0, 205, 0], [205, 205, 0],
        [0, 0, 238], [205, 0, 205], [0, 205, 205], [229, 229, 229],
        [127, 127, 127], [255, 0, 0], [0, 255, 0], [255, 255, 0],
        [92, 92, 255], [255, 0, 255], [0, 255, 255], [255, 255, 255],
    ];
    if index < 16 {
        return BASE[index as usize];
    }
    if index >= 232 {
        let v = 8 + (index - 232) * 10;
        return [v, v, v];
    }
    let n = index - 16;
    let step = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
    [step(n / 36), step((n / 6) % 6), step(n % 6)]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub x: u16,
    pub y: u16,
    pub glyph: char,
    pub color: Rgb,
    pub layer: u8,
}

pub struct Settings {
    pub count: usize,
    pub turn_interval: u32,
    pub turn_chance: Option<u32>,
    pub random_start: bool,
    pub keep: bool,
    pub colors: Vec<Rgb>,
    pub types: Vec<Tiles>,
    pub gradient: bool,
    pub palette: Vec<Rgb>,
    pub layers: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            count: 1,
            turn_interval: 13,
            turn_chance: None,
            random_start: false,
            keep: false,
            colors: [1, 2, 3, 4, 5, 6, 7, 0].map(ansi_rgb).into(),
            types: vec![Tiles::builtin(0).unwrap()],
            gradient: false,
            palette: Vec::new(),
            layers: 1,
        }
    }
}

struct Random(u64);
impl Random {
    fn seeded(seed: u64) -> Self {
        // SplitMix64 finalizer: adjacent seeds, including 0 and 1, must not
        // collapse onto the same xorshift state.
        let mut x = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^= x >> 31;
        Self(if x == 0 { 0x9e37_79b9_7f4a_7c15 } else { x })
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        // Scale the upper word without division. Bounds are screen or CLI sizes.
        (((x >> 32) * n as u64) >> 32) as usize
    }
}

struct Head {
    x: u16,
    y: u16,
    heading: usize,
    color: usize,
    tiles: usize,
    layer: u8,
    age: u32,
    phase: u32,
}

pub struct Engine {
    heads: Vec<Head>,
    rng: Random,
    frame_no: u64,
    pub settings: Settings,
}

impl Engine {
    pub fn new(
        settings: Settings,
        size: Size,
        seed: u64,
    ) -> Result<Self, alloc::collections::TryReserveError> {
        let mut settings = settings;
        if settings.colors.is_empty() {
            settings.colors = Settings::default().colors;
        }
        if settings.types.is_empty() {
            settings.types = Settings::default().types;
        }
        settings.layers = settings.layers.clamp(1, 8);
        settings.turn_interval = settings.turn_interval.max(1);
        settings.turn_chance = settings.turn_chance.map(|n| n.clamp(1, 100));
        let mut rng = Random::seeded(seed);
        let mut heads = Vec::new();
        heads.try_reserve_exact(settings.count)?;
        let mut start = |n| if settings.keep { 0 } else { rng.below(n) };
        let color = start(settings.colors.len());
        let tiles = start(settings.types.len());
        for i in 0..settings.count {
            let (x, y, heading) = if settings.random_start {
                (
                    rng.below(size.cols.max(1).into()) as u16,
                    rng.below(size.rows.max(1).into()) as u16,
                    rng.below(4),
                )
            } else {
                (size.cols / 2, size.rows / 2, 0)
            };
            heads.push(Head {
                x,
                y,
                heading,
                color: (color + i) % settings.colors.len(),
                tiles: (tiles + i) % settings.types.len(),
                // Fill from the front: with fewer pipes than layers the
                // pipes stay fast and bright instead of all going back.
                layer: (settings.layers as usize - 1 - i % settings.layers as usize) as u8,
                age: 0,
                phase: rng.below(256) as u32,
            });
        }
        Ok(Self {
            heads,
            rng,
            frame_no: 0,
            settings,
        })
    }

    pub fn resize(&mut self, size: Size) {
        if size.cols == 0 || size.rows == 0 {
            return;
        }
        for head in &mut self.heads {
            head.x %= size.cols;
            head.y %= size.rows;
        }
    }

    pub fn set_count(&mut self, count: usize, size: Size) {
        let count = count.clamp(1, 10_000);
        self.settings.count = count;
        self.heads.truncate(count);
        while self.heads.len() < count {
            let i = self.heads.len();
            let (x, y, heading) = if self.settings.random_start {
                (
                    self.rng.below(size.cols.max(1).into()) as u16,
                    self.rng.below(size.rows.max(1).into()) as u16,
                    self.rng.below(4),
                )
            } else {
                (size.cols / 2, size.rows / 2, 0)
            };
            let layers = self.settings.layers as usize;
            self.heads.push(Head {
                x,
                y,
                heading,
                color: i % self.settings.colors.len(),
                tiles: i % self.settings.types.len(),
                layer: (layers - 1 - i % layers) as u8,
                age: 0,
                phase: self.rng.below(256) as u32,
            });
        }
    }

    fn head_color(&self, head: &Head) -> Rgb {
        let cfg = &self.settings;
        let base = if cfg.gradient {
            let stops = if cfg.palette.is_empty() {
                &cfg.colors
            } else {
                &cfg.palette
            };
            if stops.len() == 1 {
                stops[0]
            } else {
                // Ping-pong through the stops. Wrapping straight from the
                // last stop to the first is a visible color jump.
                let pos = head.phase.wrapping_add(head.age) % 256;
                let pos = if pos < 128 { pos * 2 } else { (255 - pos) * 2 };
                let scaled = pos as usize * (stops.len() - 1);
                let seg = (scaled / 254).min(stops.len() - 2);
                let frac = ((scaled - seg * 254) as u32 * 255 / 254).min(255);
                let (a, b) = (stops[seg], stops[seg + 1]);
                core::array::from_fn(|i| {
                    ((a[i] as u32 * (255 - frac) + b[i] as u32 * frac) / 255) as u8
                })
            }
        } else {
            cfg.colors[head.color % cfg.colors.len()]
        };
        // Back layers are dimmer: exactly 40% at the back, 100% in front.
        let layers = cfg.layers as u32;
        let factor = if layers <= 1 {
            100
        } else {
            40 + 60 * head.layer as u32 / (layers - 1)
        };
        base.map(|v| (v as u32 * factor / 100) as u8)
    }

    pub fn frame(&mut self, size: Size, mut paint: impl FnMut(Mark)) {
        if size.cols == 0 || size.rows == 0 {
            return;
        }
        let frame_no = self.frame_no;
        self.frame_no += 1;
        // Paint back layers first so front pipes win crossings.
        for layer in 0..self.settings.layers {
            for index in 0..self.heads.len() {
                if self.heads[index].layer != layer {
                    continue;
                }
                // Front layer moves every frame, back layers slower.
                let divisor = (self.settings.layers - layer) as u64;
                if frame_no % divisor != 0 {
                    continue;
                }
                let cfg = &self.settings;
                let head = &mut self.heads[index];
                let dir = head.heading;
                let (coord, limit) = if dir & 1 == 0 {
                    (&mut head.y, size.rows)
                } else {
                    (&mut head.x, size.cols)
                };
                let positive = dir == 1 || dir == 2;
                *coord = if positive {
                    coord.wrapping_add(1)
                } else {
                    coord.wrapping_sub(1)
                };
                if *coord >= limit {
                    *coord = if positive { 0 } else { limit - 1 };
                    if !cfg.keep {
                        head.color = self.rng.below(cfg.colors.len());
                        head.tiles = self.rng.below(cfg.types.len());
                        head.phase = self.rng.below(256) as u32;
                        head.age = 0;
                    }
                }
                let should_turn = match cfg.turn_chance {
                    Some(pct) => self.rng.below(100) < pct as usize,
                    None => self.rng.below(cfg.turn_interval as usize) == 0,
                };
                let turn = if should_turn {
                    1 + self.rng.below(2)
                } else {
                    0
                };
                head.heading = (dir + [0, 1, 3][turn]) & 3;
                head.age = head.age.wrapping_add(1);
                let mark = Mark {
                    x: head.x,
                    y: head.y,
                    glyph: cfg.types[head.tiles].0[dir * 3 + turn],
                    color: [0; 3],
                    layer: head.layer,
                };
                let color = self.head_color(&self.heads[index]);
                paint(Mark { color, ..mark });
            }
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    const AREA: Size = Size { cols: 7, rows: 5 };

    #[test]
    fn moves_before_drawing_and_wraps_in_all_directions() {
        let mut e = Engine::new(Settings::default(), AREA, 123).unwrap();
        for (dir, x, y, nx, ny) in [
            (0, 2, 0, 2, 4),
            (1, 6, 3, 0, 3),
            (2, 3, 4, 3, 0),
            (3, 0, 1, 6, 1),
        ] {
            let h = &mut e.heads[0];
            (h.x, h.y, h.heading) = (x, y, dir);
            e.frame(AREA, |m| assert_eq!((m.x, m.y), (nx, ny)));
        }
    }

    #[test]
    fn crossings_are_overpainted_in_pipe_order() {
        let cfg = Settings {
            count: 2,
            keep: true,
            ..Settings::default()
        };
        let mut e = Engine::new(cfg, AREA, 0x123456789abcdef).unwrap();
        e.heads[1].x = 2;
        e.heads[1].y = 1;
        e.heads[1].heading = 1;
        let mut cell = None;
        e.frame(AREA, |m| {
            assert_eq!((m.x, m.y), (3, 1));
            cell = Some(m);
        });
        assert_eq!(cell.unwrap().color, ansi_rgb(2));
        assert_eq!(cell.unwrap().glyph, '━');
    }

    #[test]
    fn custom_matrix_and_builtin_have_same_exits() {
        assert_eq!(Tiles::custom("┃┏ ┓┛━┓  ┗┃┛┗ ┏━"), Tiles::builtin(0));
        for i in 0..12 {
            assert!(!Tiles::builtin(i).unwrap().0.contains(&' '));
        }
        assert!(Tiles::builtin(12).is_none());
        assert!(Tiles::custom("123456789abcdef\x1b").is_none());
    }

    #[test]
    fn single_cell_keeps_styles_across_edges() {
        let tiny = Size { cols: 1, rows: 1 };
        let cfg = Settings {
            count: 2,
            keep: true,
            types: vec![Tiles::builtin(6).unwrap(), Tiles::builtin(3).unwrap()],
            ..Settings::default()
        };
        let mut e = Engine::new(cfg, AREA, 53).unwrap();
        e.resize(tiny);
        for _ in 0..100 {
            e.frame(tiny, |m| {
                assert_eq!((m.x, m.y), (0, 0));
                assert_eq!(m.glyph == '.', m.color == ansi_rgb(1));
            });
        }
    }

    #[test]
    fn same_seed_same_frames() {
        let run = || {
            let cfg = Settings { count: 4, random_start: true, gradient: true, layers: 3, ..Settings::default() };
            let mut e = Engine::new(cfg, AREA, 42).unwrap();
            let mut out = Vec::new();
            for _ in 0..50 {
                e.frame(AREA, |m| out.push(m));
            }
            out
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn back_layers_move_slower_and_dimmer() {
        let cfg = Settings { count: 2, layers: 2, keep: true, colors: vec![[200, 100, 50]], ..Settings::default() };
        let mut e = Engine::new(cfg, AREA, 9).unwrap();
        let mut marks = Vec::new();
        e.frame(AREA, |m| marks.push(m));
        assert_eq!(marks.len(), 2);
        assert!(marks[0].color[0] < marks[1].color[0]);
        marks.clear();
        e.frame(AREA, |m| marks.push(m));
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].layer, 1);
    }

    #[test]
    fn gradient_color_changes_along_pipe() {
        let cfg = Settings { gradient: true, palette: vec![[255, 0, 0], [0, 0, 255]], ..Settings::default() };
        let mut e = Engine::new(cfg, AREA, 3).unwrap();
        let mut colors = Vec::new();
        for _ in 0..40 {
            e.frame(AREA, |m| colors.push(m.color));
        }
        assert!(colors.windows(2).any(|w| w[0] != w[1]));
    }

    #[test]
    fn named_sets_exist() {
        for name in ["heavy", "rounded", "light", "double", "block", "blocks", "ascii", "dots"] {
            assert!(Tiles::named(name).is_some(), "{name}");
        }
        assert!(Tiles::named("nope").is_none());
    }

    #[test]
    fn empty_palette_and_types_fall_back_to_defaults() {
        let cfg = Settings {
            colors: Vec::new(),
            types: Vec::new(),
            ..Settings::default()
        };
        let mut e = Engine::new(cfg, AREA, 7).unwrap();
        e.frame(AREA, |_| {});
    }

    #[test]
    fn seed_zero_and_one_differ() {
        let run = |seed| {
            let cfg = Settings { count: 4, random_start: true, ..Settings::default() };
            let mut e = Engine::new(cfg, AREA, seed).unwrap();
            let mut out = Vec::new();
            for _ in 0..30 { e.frame(AREA, |m| out.push(m)); }
            out
        };
        assert_ne!(run(0), run(1));
    }
    #[test]
    fn fewer_pipes_than_layers_stay_front_and_back_is_40_percent() {
        let cfg = Settings { count: 1, layers: 8, keep: true, colors: vec![[200, 100, 50]], ..Settings::default() };
        let mut e = Engine::new(cfg, AREA, 9).unwrap();
        assert_eq!(e.heads[0].layer, 7);
        let mut marks = Vec::new();
        e.frame(AREA, |m| marks.push(m));
        assert_eq!(marks[0].color, [200, 100, 50]);
        e.heads[0].layer = 0;
        assert_eq!(e.head_color(&e.heads[0]), [80, 40, 20]);
    }
    #[test]
    fn gradient_wraps_without_a_jump() {
        let cfg = Settings { gradient: true, palette: vec![[255, 0, 0], [0, 0, 255]], ..Settings::default() };
        let mut e = Engine::new(cfg, AREA, 3).unwrap();
        e.heads[0].phase = 0;
        let mut prev: Option<Rgb> = None;
        for age in 0..600 {
            e.heads[0].age = age;
            let color = e.head_color(&e.heads[0]);
            if let Some(prev) = prev {
                for i in 0..3 {
                    assert!(color[i].abs_diff(prev[i]) <= 8, "{prev:?} -> {color:?}");
                }
            }
            prev = Some(color);
        }
    }
    #[test]
    fn zero_size_and_age_wrap_do_not_panic() {
        let mut e = Engine::new(Settings::default(), AREA, 5).unwrap();
        e.resize(Size { cols: 0, rows: 0 });
        e.frame(Size { cols: 0, rows: 0 }, |_| panic!("no paint at zero size"));
        e.heads[0].age = u32::MAX;
        e.frame(AREA, |_| {});
        assert_eq!(e.heads[0].age, 0);
    }
    #[test]
    fn set_count_grows_and_shrinks() {
        let mut e = Engine::new(Settings::default(), AREA, 5).unwrap();
        e.set_count(5, AREA);
        assert_eq!(e.heads.len(), 5);
        e.set_count(2, AREA);
        assert_eq!(e.heads.len(), 2);
        assert_eq!(e.settings.count, 2);
    }
    #[test]
    fn custom_rejects_wide_and_combining_glyphs() {
        assert!(Tiles::custom("あ┏ ┓┛━┓  ┗┃┛┗ ┏━").is_none());
        assert!(Tiles::custom("\u{301}┏ ┓┛━┓  ┗┃┛┗ ┏━").is_none());
        assert!(Tiles::custom(",┏ ┓┛━┓  ┗┃┛┗ ┏━").is_some());
    }
    #[test]
    fn turns_match_exit_and_straight_probability() {
        let mut e = Engine::new(Settings::default(), AREA, 48).unwrap();
        let mut turns = [0; 4];
        for _ in 0..13000 {
            let dir = e.heads[0].heading;
            let mut glyph = ' ';
            e.frame(AREA, |m| glyph = m.glyph);
            let next = e.heads[0].heading;
            assert_eq!(
                glyph,
                "┃┏ ┓┛━┓  ┗┃┛┗ ┏━".chars().nth(4 * dir + next).unwrap()
            );
            turns[(4 + next - dir) % 4] += 1;
        }
        assert_eq!(turns[2], 0);
        for n in [turns[1], turns[3]] {
            assert!((400..600).contains(&n));
        }
    }
}
