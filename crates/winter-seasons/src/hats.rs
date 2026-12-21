//! The hats the corner pet wears, one per season. Pixel art in the Santa cap's format: rows of
//! characters and a palette. One art pixel is [`art::PIX`] points at the usual pet size.
//!
//! All of it is original art in one style: flat colours, no outlines, the light from the upper
//! left, so the right side and the underside are a shade darker. Every hat has an odd width, so
//! its middle column sits on the middle of the head.

use winter_festive::art;
use winter_festive::raster::{Canvas, Rgba};

/// One hat
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hat {
    pub name: &'static str,
    /// `rows[0]` is the top row; each character picks a colour from `palette`, '.' is empty
    pub rows: &'static [&'static str],
    /// Straight colour (red, green, blue, 0...1) per character
    pub palette: &'static [(char, [f32; 3])],
    /// How many of the bottom rows overlap the head (the Santa cap: 1)
    pub sit: u8,
    /// Shift to the right in art pixels (0 = centred on the head)
    pub dx: i8,
}

impl Hat {
    /// Size in art pixels: (width of the longest row, rows)
    pub fn size(&self) -> (usize, usize) {
        (self.rows.iter().map(|r| r.chars().count()).max().unwrap_or(0), self.rows.len())
    }

    /// Size in points at the usual pet size
    pub fn size_pt(&self) -> (f64, f64) {
        let (w, h) = self.size();
        (w as f64 * art::PIX, h as f64 * art::PIX)
    }

    /// The hat as a picture, drawn the way `art::santa_cap()` is
    pub fn canvas(&self) -> Canvas {
        let (w, h) = self.size_pt();
        let mut c = Canvas::new(w, h, art::SCALE);
        let palette: Vec<(char, Rgba)> = self.palette.iter().map(|&(k, [r, g, b])| (k, Rgba::rgb(r, g, b))).collect();
        art::pixels_at(&mut c, self.rows, art::PIX, &palette);
        c
    }
}

// Colours shared by more than one hat
const CREAM: [f32; 3] = [0.98, 0.96, 0.92];
const CREAM_SHADE: [f32; 3] = [0.88, 0.85, 0.80];
const GOLD: [f32; 3] = [0.97, 0.78, 0.30];
const GOLD_SHADE: [f32; 3] = [0.82, 0.60, 0.18];

/// Winter: exactly the cap from `art::santa_cap()`. A small round cap whose tip flops to the right
/// into a fluffy pompom, over a soft white brim as wide as the head.
#[rustfmt::skip]
pub const SANTA: Hat = Hat {
    name: "Santa cap",
    rows: &[
        "..........pp.",
        "........rdpq.",
        ".....rrrrd...",
        "...rrrrrrdd..",
        "..rrrrrrrrd..",
        ".wwwwwwwwwww.",
        "..sssssssss..",
    ],
    palette: &[
        ('r', [0.89, 0.25, 0.27]),
        ('d', [0.72, 0.16, 0.2]),
        ('p', CREAM),
        ('q', CREAM_SHADE),
        ('w', CREAM),
        ('s', CREAM_SHADE),
    ],
    sit: 1,
    dx: 0,
};

/// Autumn: an acorn cap pulled down over the head, so the head is the nut. Brown, dotted with
/// paler scales, with a short bent stem.
#[rustfmt::skip]
pub const ACORN: Hat = Hat {
    name: "Acorn cap",
    rows: &[
        ".......t.....",
        "......tt.....",
        "...blbbbld...",
        ".blbbblbbbdd.",
        "lbbblbbblbbdd",
        "bblbbblbbbldd",
        ".ddddddddddd.",
    ],
    palette: &[
        ('b', [0.62, 0.43, 0.25]),
        ('l', [0.79, 0.61, 0.39]),
        ('d', [0.44, 0.29, 0.17]),
        ('t', [0.37, 0.25, 0.15]),
    ],
    sit: 2,
    dx: 0,
};

/// Spring: a flower crown. A leafy green band around the head with three small blossoms (pink,
/// lilac, pink), the middle one a little higher.
#[rustfmt::skip]
pub const FLOWERS: Hat = Hat {
    name: "Flower crown",
    rows: &[
        "......v......",
        "..p..vyv..p..",
        ".pypl.v.lpyq.",
        "glpglggglgpld",
        ".ddddddddddd.",
    ],
    palette: &[
        ('p', [0.98, 0.58, 0.72]),
        ('q', [0.87, 0.42, 0.58]),
        ('v', [0.74, 0.66, 0.98]),
        ('y', [0.99, 0.80, 0.28]),
        ('g', [0.40, 0.68, 0.36]),
        ('l', [0.60, 0.83, 0.45]),
        ('d', [0.27, 0.50, 0.29]),
    ],
    sit: 2,
    dx: 0,
};

/// Summer: a straw sun hat. A low woven crown, a sea-blue band, and a wide brim that droops at
/// both ends.
#[rustfmt::skip]
pub const STRAW: Hat = Hat {
    name: "Straw sun hat",
    rows: &[
        "....slslssh....",
        "...lslslsshh...",
        "...slslssshh...",
        "...aaaaaaaAA...",
        ".slslslslslshh.",
        "sshhhhhhhhhhhsh",
    ],
    palette: &[
        ('s', [0.95, 0.82, 0.50]),
        ('l', [0.99, 0.91, 0.66]),
        ('h', [0.80, 0.64, 0.36]),
        ('a', [0.22, 0.62, 0.80]),
        ('A', [0.15, 0.46, 0.63]),
    ],
    sit: 1,
    dx: 0,
};

/// Rain: a yellow rain hat, the fisherman's kind. A bell shape: a narrow crown with a seam down
/// its middle, widening into a brim that slopes down all round. The front of the brim (right)
/// ends two pixels past the head; the back (left) is a long flap that keeps sloping down beside
/// the head, as far as the eyes. Only the top one of the four rows that overlap the head lies
/// across it (the shaded underside of the brim); the other three are the flap, outside the head
/// but for one shade pixel on its edge. The hat is shifted one pixel to the left so the crown
/// stays over the middle of the head.
#[rustfmt::skip]
pub const RAIN: Hat = Hat {
    name: "Rain hat",
    rows: &[
        ".......hyyyo.....",
        "......hyyoyyo....",
        ".....hhyyoyyyo...",
        ".....hyyyoyyyo...",
        "....hhhhyyyyyyo..",
        "...hyyyyyyyyyyyyo",
        "..hyyoooooooooyyo",
        ".hyyo............",
        "hyyo.............",
        "yoo..............",
    ],
    palette: &[
        ('y', [0.99, 0.80, 0.18]),
        ('h', [1.00, 0.93, 0.55]),
        ('o', [0.86, 0.61, 0.10]),
    ],
    sit: 4,
    dx: -1,
};

/// Confetti: a party cone with slanted stripes and a round pompom on its tip.
#[rustfmt::skip]
pub const PARTY: Hat = Hat {
    name: "Party cone",
    rows: &[
        "...hpq...",
        "...ppq...",
        "....a....",
        "...aaB...",
        "...abB...",
        "..abbaA..",
        "..bbaaB..",
        ".bbaabbA.",
        ".baabbaA.",
        "baabbaabB",
    ],
    palette: &[
        ('a', [0.16, 0.70, 0.76]),
        ('A', [0.10, 0.52, 0.60]),
        ('b', [0.99, 0.82, 0.30]),
        ('B', [0.86, 0.64, 0.16]),
        ('p', [0.97, 0.45, 0.63]),
        ('h', [1.00, 0.68, 0.80]),
        ('q', [0.82, 0.30, 0.48]),
    ],
    sit: 1,
    dx: 0,
};

/// Halloween: a witch hat. A wide brim, a cone whose tip is bent over to the right, and an orange
/// band with a gold buckle.
#[rustfmt::skip]
pub const WITCH: Hat = Hat {
    name: "Witch hat",
    rows: &[
        "..........pd...",
        "........pppd...",
        ".......ppd.....",
        "......pppd.....",
        "......pppd.....",
        ".....ppppd.....",
        "....oogkgoO....",
        "pppppppppppppdd",
        ".ddddddddddddd.",
    ],
    palette: &[
        ('p', [0.42, 0.30, 0.60]),
        ('d', [0.29, 0.20, 0.44]),
        ('o', [0.96, 0.55, 0.16]),
        ('O', [0.80, 0.40, 0.10]),
        ('g', GOLD),
        ('k', [0.29, 0.20, 0.44]),
    ],
    sit: 1,
    dx: 0,
};

/// Valentine's Day: a pink headband with two hearts on gold springs, one bobbing lower than the
/// other.
#[rustfmt::skip]
pub const HEARTS: Hat = Hat {
    name: "Heart headband",
    rows: &[
        ".r.r.........",
        "rhrrd....r.r.",
        ".rrd....rhrrd",
        "..d......rrd.",
        ".ss.......d..",
        "..SS.....ss..",
        ".ss.......SS.",
        "..SS.....ss..",
        "bbbbbbbbbbbcc",
    ],
    palette: &[
        ('r', [0.95, 0.27, 0.42]),
        ('h', [0.99, 0.62, 0.72]),
        ('d', [0.76, 0.15, 0.30]),
        ('s', GOLD),
        ('S', GOLD_SHADE),
        ('b', [0.98, 0.56, 0.70]),
        ('c', [0.86, 0.40, 0.56]),
    ],
    sit: 1,
    dx: 0,
};

/// New Year: a black top hat with a gold band. The black is a blue-grey charcoal with a paler top
/// and left edge, and its shaded side is not quite black, so the hat still shows over a dark
/// desktop. The brim is one pixel wider than the head on each side.
#[rustfmt::skip]
pub const TOP_HAT: Hat = Hat {
    name: "Top hat",
    rows: &[
        "...hhhhhhd...",
        "...hkkkkkd...",
        "...hkkkkkd...",
        "...hkkkkkd...",
        "...hkkkkkd...",
        "...gggggGG...",
        "hhhkkkkkkkkkd",
        ".ddddddddddd.",
    ],
    palette: &[
        ('k', [0.25, 0.25, 0.33]),
        ('h', [0.44, 0.44, 0.56]),
        ('d', [0.18, 0.18, 0.25]),
        ('g', GOLD),
        ('G', GOLD_SHADE),
    ],
    sit: 1,
    dx: 0,
};

/// Every hat, in the order of the seasons: winter, autumn, spring, summer, rain, confetti,
/// Halloween, Valentine's Day, New Year.
///
/// The list of seasons in the design starts with "none", which has no hat, so winter is number 1
/// there and number 0 here: a season's hat is at its place in the season list minus one.
pub const ALL: [&Hat; 9] = [&SANTA, &ACORN, &FLOWERS, &STRAW, &RAIN, &PARTY, &WITCH, &HEARTS, &TOP_HAT];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn santa_is_the_existing_cap() {
        let (ours, theirs) = (SANTA.canvas(), art::santa_cap());
        assert_eq!((ours.pixel_width(), ours.pixel_height()), (theirs.pixel_width(), theirs.pixel_height()));
        assert_eq!(ours.to_rgba8(), theirs.to_rgba8());
        assert_eq!(SANTA.size_pt(), art::SANTA_CAP);
    }

    #[test]
    fn every_hat_is_well_formed() {
        for hat in ALL {
            let (w, h) = hat.size();
            assert!(hat.rows.iter().all(|r| r.chars().count() == w), "{}: rows differ in length", hat.name);
            let mut used: Vec<char> = Vec::new();
            for ch in hat.rows.iter().flat_map(|r| r.chars()).filter(|&ch| ch != '.') {
                assert!(hat.palette.iter().any(|&(k, _)| k == ch), "{}: '{ch}' is not in the palette", hat.name);
                if !used.contains(&ch) {
                    used.push(ch);
                }
            }
            let mut colours: Vec<[f32; 3]> = Vec::new();
            for ch in used {
                let colour = hat.palette.iter().find(|&&(k, _)| k == ch).unwrap().1;
                if !colours.contains(&colour) {
                    colours.push(colour);
                }
            }
            assert!(colours.len() >= 3, "{}: only {} colours", hat.name, colours.len());
            for (i, &(k, _)) in hat.palette.iter().enumerate() {
                // Drawing takes the first entry for a character, so a second one would never show
                assert!(hat.palette[..i].iter().all(|&(other, _)| other != k), "{}: '{k}' is in the palette twice", hat.name);
            }
            assert!(hat.sit >= 1 && (hat.sit as usize) < h, "{}: sit {} of {h} rows", hat.name, hat.sit);
            assert!(w <= 17 && h <= 13, "{}: {w} x {h} is too big", hat.name);
        }
    }

    #[test]
    fn every_hat_has_its_own_name() {
        for (i, hat) in ALL.iter().enumerate() {
            assert!(ALL[..i].iter().all(|other| other.name != hat.name), "two hats are called {}", hat.name);
        }
    }

    #[test]
    fn every_hat_has_a_middle_column() {
        // An odd width puts the middle column on the middle of the head
        for hat in ALL {
            assert_eq!(hat.size().0 % 2, 1, "{}", hat.name);
        }
    }

    #[test]
    fn canvas_matches_the_rows() {
        // The middle of every art pixel is either clear or the colour its character names
        for hat in ALL {
            let c = hat.canvas();
            let (w, h) = hat.size();
            let per = (art::PIX * art::SCALE) as usize;
            assert_eq!((c.pixel_width() as usize, c.pixel_height() as usize), (w * per, h * per), "{}", hat.name);
            for (r, row) in hat.rows.iter().enumerate() {
                for (col, ch) in row.chars().enumerate() {
                    let got = c.pixel(col * per + per / 2, r * per + per / 2);
                    match hat.palette.iter().find(|&&(k, _)| k == ch) {
                        Some(&(_, [red, green, blue])) => assert_eq!(got, [red, green, blue, 1.0], "{} at {col},{r}", hat.name),
                        None => assert_eq!(got, [0.0; 4], "{} at {col},{r}", hat.name),
                    }
                }
            }
        }
    }
}
