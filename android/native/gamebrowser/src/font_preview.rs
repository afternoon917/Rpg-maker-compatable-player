//! The preview in the settings of the fonts.

use easyrpg::engine::file_font::FileFont;
use easyrpg::engine::font::{Font, system_color};
use easyrpg::engine::text_draw::{self, Align};
use easyrpg::engine::view::cache::SYSTEM_PNG;
use easyrpg::files::Stream;
use easyrpg::gfx::bitmap::{Bitmap, Flags};
use easyrpg::gfx::color::Color;

/// The size that Java expects: that of the text in a message box, and two lines more
const WIDTH: i32 = 304;
const LINE: i32 = 16;
const LINES: i32 = 6;

const TEXT: [&str; LINES as usize] = [
    "TheQuickBrownFoxJumpsOverTheLazyDog.!?1234567890=&#%",
    "色は匂えど散りぬるを我が世誰ぞ常ならん有為の奥山今#日越えて浅き夢見じ酔いもせず",
    "天地玄黃宇宙洪荒日月盈昃辰宿列張寒來暑往秋收冬藏閏#餘成歲律呂調陽",
    "키스의고유조건은입술끼리만나야하고특별한기술은필요#치않다",
    "(+)[-]{*}</>ÀÁÂÃÄÅÆÇАБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬ#ЭЮЯ",
    "ÈÉÊËÌÍÎÏÐÑÒÓÔÕÖØÙÚÛÜÝÞßàáâãäåæçèéêëìíîïðñòóôõöøùúû#üýþÿ",
];

/// Red, green, blue and alpha of every pixel. `file` is the font and its size, without it the
/// built-in one is drawn. The second font is the one with serifs (Mincho). `None` if the file is
/// not a font.
pub fn draw(file: Option<(Stream, i32)>, is_first_font: bool) -> Option<Vec<u8>> {
    let mut font = Font::new(None, !is_first_font);
    if let Some((file, size)) = file {
        let file = FileFont::for_preview(file, size, !is_first_font)?;
        font = font.with_file(file);
    }
    let flags = Flags {
        system: true,
        ..Default::default()
    };
    let system = Bitmap::from_file(SYSTEM_PNG, "", true, flags)?;
    let mut picture = Bitmap::with_color(WIDTH, LINE * LINES, Color::new(0, 0, 0, 255))?;
    for (y, line) in (2..).step_by(LINE as usize).zip(TEXT) {
        let color = (&system, system_color::DEFAULT);
        text_draw::draw(&mut picture, (0, y), &font, color, line, Align::Left);
    }
    let bytes = picture.pixels().iter().flat_map(|pixel| {
        let [_, red, green, blue] = pixel.to_be_bytes();
        [red, green, blue, 255]
    });
    Some(bytes.collect())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn every_line_has_text() {
        let first = draw(None, true).unwrap();
        assert_eq!(first.len(), 304 * 96 * 4);
        for line in first.chunks(304 * 16 * 4) {
            let white = line.chunks(4).filter(|pixel| pixel[0] > 200).count();
            assert!(white > 100, "{white}");
        }
        assert_ne!(first, draw(None, false).unwrap());
        let not_a_font = Stream::Memory(Cursor::new(b"text".as_slice().into()));
        assert!(draw(Some((not_a_font, 12)), true).is_none());
    }
}
