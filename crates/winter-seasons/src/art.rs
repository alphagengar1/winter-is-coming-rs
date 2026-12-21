//! Small helpers every season's pictures share: a drawn picture that is kept, putting a run of
//! pictures into the atlas, and writing out a table of colours.
//!
//! A season draws its pieces once, with the rasterizer in winter-festive, into [`Picture`]s that it
//! keeps in a `OnceLock`. Its `look` then hands the same pixels to the atlas every time it is asked,
//! and the atlas answers with the slots it gave the first time, so asking again costs a few name
//! lookups and no drawing.

use winter_festive::raster::Canvas;
use winter_render::{SpriteSink, NO_SLOT};

/// One drawn picture, ready for the atlas
pub struct Picture {
    /// Its name in the atlas, "<season>.<name>"
    pub key: &'static str,
    pub width: u32,
    pub height: u32,
    /// Premultiplied RGBA8, top row first
    pub rgba: Vec<u8>,
}

impl Picture {
    /// Keep what was drawn on `canvas` under `key`
    pub fn from_canvas(key: &'static str, canvas: &Canvas) -> Self {
        Picture { key, width: canvas.pixel_width(), height: canvas.pixel_height(), rgba: canvas.to_rgba8() }
    }
}

/// Put `pictures` into the atlas and return the slot of the first. A look finds the other pictures
/// of a kind by counting on from the first, so the run has to sit in slots that follow each other.
/// If the atlas is full, or the slots do not follow each other, the answer is [`NO_SLOT`] and the
/// renderer leaves those pieces out instead of drawing the wrong picture.
pub fn register(sink: &mut dyn SpriteSink, pictures: &[Picture]) -> u16 {
    let mut first = NO_SLOT;
    let mut whole = true;
    for (i, p) in pictures.iter().enumerate() {
        let slot = sink.atlas_slot(p.key, p.width, p.height, &p.rgba);
        if i == 0 {
            first = slot;
        }
        whole &= slot != NO_SLOT && first != NO_SLOT && slot as usize == first as usize + i;
    }
    if whole { first } else { NO_SLOT }
}

/// The slot `i` places after `first` in a run from [`register`]; a run that was left out stays left out
pub fn nth(first: u16, i: u16) -> u16 {
    if first == NO_SLOT { NO_SLOT } else { first.saturating_add(i) }
}

/// A table of up to eight colours for a look; the places not given stay white ("as drawn")
pub const fn colours<const N: usize>(list: [[u8; 3]; N]) -> [[u8; 3]; 8] {
    let mut out = [[255; 3]; 8];
    let mut i = 0;
    while i < N && i < 8 {
        out[i] = list[i];
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use winter_render::RecordingSink;

    fn picture(key: &'static str, side: u32) -> Picture {
        Picture { key, width: side, height: side, rgba: vec![255; (side * side * 4) as usize] }
    }

    #[test]
    fn a_run_of_pictures_gets_slots_that_follow_each_other() {
        let mut sink = RecordingSink::default();
        let run = [picture("t.a", 4), picture("t.b", 6), picture("t.c", 4)];
        let first = register(&mut sink, &run);
        assert_ne!(first, NO_SLOT);
        assert_eq!(sink.slots.len(), 3);
        // Asking again gives the same answer and adds nothing
        assert_eq!(register(&mut sink, &run), first);
        assert_eq!(sink.slots.len(), 3);
    }

    #[test]
    fn a_run_that_is_split_up_is_left_out() {
        let mut sink = RecordingSink::default();
        register(&mut sink, &[picture("t.b", 4)]);
        // "t.b" already sits before "t.a", so the two cannot be counted on from the first
        assert_eq!(register(&mut sink, &[picture("t.a", 4), picture("t.b", 4)]), NO_SLOT);
        assert_eq!((nth(NO_SLOT, 2), nth(40, 2)), (NO_SLOT, 42));
    }

    #[test]
    fn colours_fill_the_rest_with_white() {
        let c = colours([[1, 2, 3], [4, 5, 6]]);
        assert_eq!((c[0], c[1], c[2], c[7]), ([1, 2, 3], [4, 5, 6], [255; 3], [255; 3]));
    }
}
