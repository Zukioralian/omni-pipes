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
        ];
        let mut chars = rows.get(index)?.chars();
        Some(Self(core::array::from_fn(|_| chars.next().unwrap())))
    }

    pub fn custom(s: &str) -> Option<Self> {
        let mut table = [' '; 16];
        let mut chars = s.chars();
        for slot in &mut table {
            *slot = chars.next().filter(|c| !c.is_control())?;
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub x: u16,
    pub y: u16,
    pub glyph: char,
    pub color: u8,
}

pub struct Settings {
    pub count: usize,
    pub turn_interval: u32,
    pub random_start: bool,
    pub keep: bool,
    pub colors: Vec<u8>,
    pub types: Vec<Tiles>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            count: 1,
            turn_interval: 13,
            random_start: false,
            keep: false,
            colors: vec![1, 2, 3, 4, 5, 6, 7, 0],
            types: vec![Tiles::builtin(0).unwrap()],
        }
    }
}

struct Random(u64);
impl Random {
    fn below(&mut self, n: usize) -> usize {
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
    color: u8,
    tiles: usize,
}

pub struct Engine {
    heads: Vec<Head>,
    rng: Random,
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
        let mut rng = Random(seed.max(1));
        let mut heads = Vec::new();
        heads.try_reserve_exact(settings.count)?;
        let mut start = |n| if settings.keep { 0 } else { rng.below(n) };
        let color = start(settings.colors.len());
        let tiles = start(settings.types.len());
        for i in 0..settings.count {
            let (x, y, heading) = if settings.random_start {
                (
                    rng.below(size.cols.into()) as u16,
                    rng.below(size.rows.into()) as u16,
                    rng.below(4),
                )
            } else {
                (size.cols / 2, size.rows / 2, 0)
            };
            heads.push(Head {
                x,
                y,
                heading,
                color: settings.colors[(color + i) % settings.colors.len()],
                tiles: (tiles + i) % settings.types.len(),
            });
        }
        Ok(Self {
            heads,
            rng,
            settings,
        })
    }

    pub fn resize(&mut self, size: Size) {
        for head in &mut self.heads {
            head.x %= size.cols;
            head.y %= size.rows;
        }
    }

    pub fn frame(&mut self, size: Size, mut paint: impl FnMut(Mark)) {
        let cfg = &self.settings;
        for head in &mut self.heads {
            let dir = head.heading;
            let (coord, limit) = if dir & 1 == 0 {
                (&mut head.y, size.rows)
            } else {
                (&mut head.x, size.cols)
            };
            let positive = dir == 1 || dir == 2;
            *coord = if positive {
                *coord + 1
            } else {
                coord.wrapping_sub(1)
            };
            if *coord >= limit {
                *coord = if positive { 0 } else { limit - 1 };
                if !cfg.keep {
                    head.color = cfg.colors[self.rng.below(cfg.colors.len())];
                    head.tiles = self.rng.below(cfg.types.len());
                }
            }
            let turn = if self.rng.below(cfg.turn_interval as usize) == 0 {
                1 + self.rng.below(2)
            } else {
                0
            };
            head.heading = (dir + [0, 1, 3][turn]) & 3;
            paint(Mark {
                x: head.x,
                y: head.y,
                glyph: cfg.types[head.tiles].0[dir * 3 + turn],
                color: head.color,
            });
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
        assert_eq!(cell.unwrap().color, 2);
        assert_eq!(cell.unwrap().glyph, '━');
    }

    #[test]
    fn custom_matrix_and_builtin_have_same_exits() {
        assert_eq!(Tiles::custom("┃┏ ┓┛━┓  ┗┃┛┗ ┏━"), Tiles::builtin(0));
        for i in 0..10 {
            assert!(!Tiles::builtin(i).unwrap().0.contains(&' '));
        }
        assert!(Tiles::builtin(10).is_none());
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
                assert_eq!(m.glyph == '.', m.color == 1);
            });
        }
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
