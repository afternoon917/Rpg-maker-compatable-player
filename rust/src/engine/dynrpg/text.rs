//! Texts on the screen: `src/dynrpg_textplugin.cpp`. Each one belongs to a picture: it is above
//! it, as transparent as it, and only visible as long as the picture is.

use super::{Call, settings};
use crate::engine::font::Font;
use crate::engine::game::Game;
use crate::engine::message::parse_param;
use crate::engine::output;
use crate::engine::text_draw::{self, Align};
use crate::engine::view::cache;
use crate::engine::view::list::{Id, Z};
use crate::engine::view::sprite_picture::SpritePicture;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::opacity::Opacity;
use crate::lcf::{self, SavePicture};
use crate::text::{atoi, decode_utf8, read_utf8};
use std::collections::{BTreeMap, HashMap};

/// Longer lines are cut. They are far too wide to be drawn, but a line that contains itself
/// (`\x[]`) can double its length again and again.
const MAX_LINE_BYTES: usize = 1 << 16;

/// Images from this width or height on are never drawn.
const MAX_SIZE: i32 = 0x7fff;
const MAX_PIXELS: i64 = 1 << 26;

/// How deep texts name other texts. In the original the stack is full at some point.
const MAX_DEPTH: u32 = 100;

/// Limits of this port: a loop can write one text after the other and append to them without end.
const MAX_TEXTS: usize = 1 << 12;
const MAX_TEXT_BYTES: usize = 1 << 17;

pub struct TextPlugin {
    plugin: usize,
    /// `default_pic_id`: the picture of a text when `write_text` gives none
    default_picture_id: i32,
    /// `graphics`: the numbers of the texts by their IDs
    ids: BTreeMap<String, u32>,
    texts: HashMap<u32, Text>,
    next_number: u32,
}

/// `DynRpgText`
#[derive(Default)]
struct Text {
    /// 0 until its picture has a sprite
    z: Z,
    lines: Vec<String>,
    /// Of the bitmap
    size: (i32, i32),
    /// `None` without lines, and if the size is too large to draw it
    bitmap: Option<Bitmap>,
    picture_id: i32,
    x: i32,
    y: i32,
    color: i32,
    /// To the map
    fixed: bool,
}

impl Text {
    fn set_picture_id(&mut self, game: &Game, picture_id: i32) {
        self.picture_id = picture_id;
        if let Some(sprite) = game.view.pictures.get(&picture_id) {
            self.z = sprite.z + 1;
        }
    }

    /// Makes an empty bitmap.
    fn resize(&mut self, width: i32, height: i32) {
        self.size = (width, height);
        let is_possible = width < MAX_SIZE
            && height < MAX_SIZE
            && i64::from(width) * i64::from(height) <= MAX_PIXELS;
        let bitmap = is_possible.then(|| Bitmap::new(width, height, true));
        self.bitmap = bitmap.flatten();
    }

    /// `TextDraw`
    fn draw_line(&mut self, game: &Game, font: &Font, y: i32, line: &str) {
        if let Some(bitmap) = &mut self.bitmap {
            let system = cache::system_or_black(game, false);
            let ink = (&*system, self.color);
            text_draw::draw(bitmap, (0, y), font, ink, line, Align::Left);
        }
    }
}

impl TextPlugin {
    /// The name of the library and of its section in `DynRPG.ini`
    pub const DLL_NAME: &str = "DynTextPlugin";

    pub fn new(game: &mut Game, plugin: usize) -> Self {
        let picture_id = settings(game).get_integer(Self::DLL_NAME, "PictureID");
        Self {
            plugin,
            default_picture_id: picture_id.unwrap_or(1) as i32,
            ids: BTreeMap::new(),
            texts: HashMap::new(),
            next_number: 0,
        }
    }

    /// `ParseText`: the text with its commands (`\v[1]`, `\i[1]`) replaced. `PendingMessage` does
    /// the same for messages with other commands.
    fn parse_text(&self, game: &Game, text: &str, depth: u32) -> String {
        let text: Vec<char> = text.chars().filter(|c| !c.is_ascii_control()).collect();
        let mut result = Vec::with_capacity(text.len());
        let mut at = 0;
        // One byte is taken as the command. When that is the first of a longer character and a
        // value comes next, the other bytes are lost
        let mut lost = 0;
        while let Some(character) = text.get(at).copied() {
            at += 1;
            let lost_here = std::mem::take(&mut lost);
            let mut push = |character: char| {
                result.extend(character.encode_utf8(&mut [0; 4]).as_bytes());
            };
            if character != game.env.escape_char {
                push(character);
                continue;
            }
            let Some(command) = text.get(at).copied() else {
                push(character);
                break;
            };
            at += 1;
            let Some(value) = self.insert(game, command, &text, &mut at, depth) else {
                push(character);
                push(command);
                lost = command.len_utf8() - 1;
                continue;
            };
            result.truncate(result.len() - lost_here);
            result.extend(value.as_bytes());
            if result.len() > MAX_LINE_BYTES {
                break;
            }
        }
        let mut result = read_utf8(&result);
        result.truncate(result.floor_char_boundary(MAX_LINE_BYTES));
        result
    }

    /// `CommandCodeInserter`: what is there for the command. Its brackets begin at `at`. `None` if
    /// it is no command.
    fn insert(
        &self,
        game: &Game,
        command: char,
        text: &[char],
        at: &mut usize,
        depth: u32,
    ) -> Option<String> {
        let mut parameter = |letter: char| {
            let value;
            (value, *at) = parse_param(game, text, *at, letter);
            value
        };
        let db = &game.env.db;
        let or_invalid = |found: Option<&str>, kind: &str, id: i32| {
            if found.is_none() {
                output::debug(format_args!("DynTextPlugin: Invalid {kind} Id {id}"));
            }
            found.unwrap_or_default().to_owned()
        };
        Some(match command {
            'I' | 'i' => {
                let id = parameter('I');
                let item = lcf::element(&db.items, id).map(|item| match command {
                    'i' => item.name.as_str(),
                    _ => &item.description,
                });
                or_invalid(item, "Item", id)
            }
            'T' | 't' => {
                let id = parameter('T');
                let skill = lcf::element(&db.skills, id).map(|skill| match command {
                    't' => skill.name.as_str(),
                    _ => &skill.description,
                });
                or_invalid(skill, "Skill", id)
            }
            'a' => {
                let id = parameter('A');
                let state = lcf::element(&db.states, id);
                or_invalid(state.map(|state| state.name.as_str()), "Condition", id)
            }
            'N' => {
                let id = parameter('N');
                let Some(actor) = game.actors.get(id) else {
                    output::warning(format_args!("Invalid Actor Id {id} in DynTextPlugin text"));
                    return Some(String::new());
                };
                actor.title(&game.env).to_owned()
            }
            'x' | 'X' => {
                let id;
                (id, *at) = parse_string_param(game, text, *at);
                let number = self.find(game, &id, depth + 1);
                let text = number.and_then(|number| self.texts.get(&number));
                // While the text is made or changed this is its line as it is now
                (text.and_then(|text| text.lines.first()).cloned()).unwrap_or_default()
            }
            // `DefaultCommandInserter`
            'n' => {
                let id = parameter('N');
                let Some(actor) = game.actors.get(id) else {
                    output::warning(format_args!("Invalid Actor Id {id} in message text"));
                    return Some(String::new());
                };
                actor.name(&game.env).to_owned()
            }
            'V' | 'v' => game.variables.get(parameter('V')).to_string(),
            _ => return None,
        })
    }

    /// `GetTextHandle`: the number of the text with this ID, which can have commands too.
    fn find(&self, game: &Game, id: &[u8], depth: u32) -> Option<u32> {
        let parsed = (str::from_utf8(id).ok())
            .filter(|_| depth <= MAX_DEPTH)
            .map(|id| self.parse_text(game, id, depth));
        let number = parsed.as_ref().and_then(|id| self.ids.get(id)).copied();
        if number.is_none() {
            let id = parsed.unwrap_or_else(|| String::from_utf8_lossy(id).into_owned());
            output::debug(format_args!("DynTextPlugin: No text with ID {id} found"));
        }
        number
    }

    /// `GetTextHandle` for a function
    fn find_mut(&mut self, game: &Game, id: &str) -> Option<(u32, &mut Text)> {
        let number = self.find(game, id.as_bytes(), 0)?;
        Some((number, self.texts.get_mut(&number)?))
    }

    /// `Refresh`: replaces commands in all lines and draws them. Sic: the lines keep the values, so
    /// the next time only commands that came with the values are replaced.
    fn refresh(&mut self, game: &Game, number: u32) {
        let font = Font::current(&game.env, &game.system.data);
        let mut heights = Vec::new();
        let (mut width, mut height) = (0, 0_i32);
        for index in 0.. {
            let line = self
                .texts
                .get(&number)
                .and_then(|text| text.lines.get(index));
            let Some(line) = line else {
                break;
            };
            let line = self.parse_text(game, line, 0);
            let size = text_draw::size(&font, &line);
            width = width.max(size.width);
            heights.push(height);
            height = height.saturating_add(size.height + 2);
            if let Some(text) = self.texts.get_mut(&number) {
                text.lines[index] = line;
            }
        }
        let Some(text) = self.texts.get_mut(&number) else {
            return;
        };
        if text.lines.is_empty() {
            text.bitmap = None;
            return;
        }
        text.resize(width, height);
        let lines = std::mem::take(&mut text.lines);
        for (line, y) in lines.iter().zip(heights) {
            text.draw_line(game, &font, y, line);
        }
        text.lines = lines;
        text.set_picture_id(game, text.picture_id);
    }

    /// `AddLine`. Only the new line is drawn, the others stay as they were drawn, also in the
    /// colors of another system graphic.
    fn add_line(&mut self, game: &Game, number: u32, line: &str) {
        let Some(text) = self.texts.get_mut(&number) else {
            return;
        };
        let bytes: usize = { text.lines.iter() }.map(|line| line.len() + 24).sum();
        if bytes > MAX_TEXT_BYTES {
            return;
        }
        if text.lines.is_empty() {
            text.lines.push(line.to_owned());
            self.refresh(game, number);
            return;
        }
        let line = self.parse_text(game, line, 0);
        let font = Font::current(&game.env, &game.system.data);
        let size = text_draw::size(&font, &line);
        if let Some(text) = self.texts.get_mut(&number) {
            let (width, height) = text.size;
            let old = text.bitmap.take();
            text.resize(
                width.max(size.width),
                height.saturating_add(size.height + 2),
            );
            if let (Some(bitmap), Some(old)) = (&mut text.bitmap, &old) {
                bitmap.blit(0, 0, old, &old.rect(), Opacity::OPAQUE);
            }
            text.draw_line(game, &font, height, &line);
            text.lines.push(line);
        }
    }

    /// The constructor. `texts` has the text then, but no ID belongs to it yet.
    fn create<'a>(
        &mut self,
        game: &mut Game,
        (picture_id, x, y): (i32, i32, i32),
        lines: impl IntoIterator<Item = &'a str>,
    ) -> u32 {
        let number = self.next_number;
        self.next_number = number.wrapping_add(1);
        let text = Text {
            picture_id,
            x,
            y,
            ..Default::default()
        };
        self.texts.insert(number, text);
        game.view.list.add(Id::DynRpg {
            plugin: self.plugin,
            id: number,
        });
        for line in lines {
            self.add_line(game, number, line);
        }
        number
    }

    /// Gives a text its ID. If there is another one with it that one is gone.
    fn insert_text(&mut self, id: String, number: u32) {
        if let Some(old) = self.ids.insert(id, number) {
            self.texts.remove(&old);
        }
    }

    /// False if the function is not one of this plugin.
    pub fn invoke(&mut self, game: &mut Game, call: &mut Call) -> bool {
        // `None` after a wrong argument or if there is no such text
        let _: Option<()> = match call.function {
            "write_text" => self.write_text(game, call),
            "append_line" => self.append_line(game, call),
            "append_text" => self.append_text(game, call),
            "change_text" => self.change_text(game, call),
            "change_position" => self.change_position(game, call),
            "remove_text" => self.remove_text(game, call),
            "remove_all" => {
                self.ids.clear();
                self.texts.clear();
                None
            }
            _ => return false,
        };
        true
    }

    fn write_text(&mut self, game: &mut Game, call: &Call) -> Option<()> {
        let (id, x, y, text) = call.args::<(&str, i32, i32, &str)>(0)?;
        // Sic: before its commands are replaced. With them a text is made anew
        if self.ids.contains_key(id) || self.texts.len() >= MAX_TEXTS {
            return None;
        }
        let id = self.parse_text(game, id, 0);
        let number = self.create(game, (self.default_picture_id, x, y), [text]);
        self.insert_text(id, number);

        if call.args.len() > 4 {
            let (fixed,) = call.skip(4).args::<(&str,)>(0)?;
            self.texts.get_mut(&number)?.fixed = fixed == "fixed";
        }
        if call.args.len() > 5 {
            let (color,) = call.skip(5).args(0)?;
            self.texts.get_mut(&number)?.color = color;
            self.refresh(game, number);
        }
        if call.args.len() > 6 {
            let (picture_id,) = call.skip(6).args(0)?;
            self.texts
                .get_mut(&number)?
                .set_picture_id(game, picture_id);
        }
        Some(())
    }

    fn append_line(&mut self, game: &Game, call: &Call) -> Option<()> {
        let (id, line) = call.args::<(&str, &str)>(0)?;
        let (number, _) = self.find_mut(game, id)?;
        self.add_line(game, number, line);
        Some(())
    }

    fn append_text(&mut self, game: &Game, call: &Call) -> Option<()> {
        // Sic: warnings name the other function
        let call = Call {
            function: "append_line",
            ..*call
        };
        let (id, added) = call.args::<(&str, &str)>(0)?;
        let (number, text) = self.find_mut(game, id)?;
        match text.lines.last_mut() {
            Some(line) => line.push_str(added),
            None => text.lines.push(added.to_owned()),
        }
        self.refresh(game, number);
        Some(())
    }

    fn change_text(&mut self, game: &Game, call: &Call) -> Option<()> {
        let (id, line, color) = call.args::<(&str, &str, &str)>(0)?;
        let (number, text) = self.find_mut(game, id)?;
        text.lines = vec![line.to_owned()];
        if color != "end" {
            text.color = atoi(color.as_bytes());
        }
        self.refresh(game, number);
        Some(())
    }

    fn change_position(&mut self, game: &Game, call: &Call) -> Option<()> {
        let (id, x, y) = call.args::<(&str, i32, i32)>(0)?;
        let (_, text) = self.find_mut(game, id)?;
        (text.x, text.y) = (x, y);
        Some(())
    }

    fn remove_text(&mut self, game: &Game, call: &Call) -> Option<()> {
        let (id,) = call.args::<(&str,)>(0)?;
        let number = self.ids.remove(&self.parse_text(game, id, 0))?;
        self.texts.remove(&number);
        Some(())
    }

    pub fn update(&mut self, game: &mut Game) {
        for text in self.texts.values_mut() {
            if text.z == 0 {
                text.set_picture_id(game, text.picture_id);
            }
        }
    }

    /// Records of eight parts with `,` between them. In a text it is 1, and `\n` begins a line.
    pub fn load(&mut self, game: &mut Game, data: &[u8]) {
        let data = decode_utf8(data);
        let parts: Vec<&str> = data.split(',').collect();
        for record in parts.chunks_exact(8).take(MAX_TEXTS) {
            let number = |index: usize| atoi(record[index].as_bytes());
            // The transparency is not used, it is that of the picture
            let &[_, _, lines, _, _, fixed, _, id] = record else {
                continue;
            };
            let lines = lines.replace('\x01', ",");
            let place = (number(6), number(0), number(1));
            let text = self.create(game, place, lines.split('\n'));
            let id = id.split('\0').next().unwrap_or_default();
            self.insert_text(id.to_owned(), text);
            if let Some(text) = self.texts.get_mut(&text) {
                text.color = number(3);
                text.fixed = fixed == "1";
            }
            self.refresh(game, text);
        }
    }

    /// Sic: the original writes all texts in the format of [`TextPlugin::load`] and then returns
    /// nothing instead, so they are gone in a loaded game.
    pub fn save(&self, _game: &Game) -> Vec<u8> {
        Vec::new()
    }

    pub fn place(&self, id: u32) -> Option<(Z, bool)> {
        Some((self.texts.get(&id)?.z, true))
    }

    pub fn draw(
        &self,
        game: &Game,
        pictures: &BTreeMap<i32, SpritePicture>,
        id: u32,
        screen: &mut Bitmap,
    ) {
        let Some(text) = self.texts.get(&id) else {
            return;
        };
        // A picture that was erased keeps its sprite
        let picture = game.pictures.get(text.picture_id);
        let exists = picture.is_some_and(|picture| {
            let data = &picture.data;
            !data.name.is_empty() || data.easyrpg_type != SavePicture::EASYRPG_TYPE_DEFAULT
        });
        let (Some(bitmap), Some(sprite), true) =
            (&text.bitmap, pictures.get(&text.picture_id), exists)
        else {
            return;
        };
        let (mut x, mut y) = (text.x, text.y);
        if text.fixed {
            // Without the shaking of the screen
            x = x.wrapping_sub(game.map.info.position_x / 16);
            y = y.wrapping_sub(game.map.info.position_y / 16);
        }
        // The official plugin has these two pixels too, nobody knows why
        let opacity = Opacity::new(sprite.sprite.opacity());
        screen.blit(x, y.wrapping_add(2), bitmap, &bitmap.rect(), opacity);
    }
}

/// `ParseStringParam`: the text in brackets behind the command at `at`, and where it goes on.
/// Sic: of a longer character only the first byte is taken, which is no text any more, and of
/// `\v[1]` in it the `\` stays before the value.
fn parse_string_param(game: &Game, text: &[char], mut at: usize) -> (Vec<u8>, usize) {
    let mut value = Vec::new();
    if text.get(at) != Some(&'[') {
        return (value, at);
    }
    at += 1;
    while let Some(character) = text.get(at).filter(|character| **character != ']') {
        value.push(character.encode_utf8(&mut [0; 4]).as_bytes()[0]);
        at += 1;
        if *character == game.env.escape_char && matches!(text.get(at), Some('V' | 'v')) {
            let variable_id;
            (variable_id, at) = parse_param(game, text, at + 1, 'V');
            let number = game.variables.get(variable_id);
            value.extend(number.to_string().bytes());
        }
    }
    (value, (at + 1).min(text.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::game::InterpreterId;
    use crate::engine::testing;
    use crate::engine::variables::Op;

    fn plugin_with(texts: &[(&str, &str)]) -> (Game, TextPlugin) {
        let mut game = testing::game(vec![]);
        let mut plugin = TextPlugin::new(&mut game, 0);
        for (id, text) in texts {
            invoke(&mut plugin, &mut game, "write_text", &[id, "0", "0", text]);
        }
        (game, plugin)
    }

    fn invoke(plugin: &mut TextPlugin, game: &mut Game, function: &str, args: &[&str]) {
        let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        let mut call = Call {
            function,
            args: &args,
            comment: "",
            interpreter: InterpreterId::Foreground,
            yields: false,
        };
        assert!(plugin.invoke(game, &mut call), "{function}");
    }

    fn lines<'a>(plugin: &'a TextPlugin, id: &str) -> &'a [String] {
        &plugin.texts[&plugin.ids[id]].lines
    }

    /// The original would take all memory.
    #[test]
    fn line_that_contains_itself_again_and_again_ends() {
        let (mut game, mut plugin) = plugin_with(&[("a", "text")]);
        for _ in 0..40 {
            invoke(&mut plugin, &mut game, "append_text", &["a", "\\x[a]"]);
        }
        assert_eq!(lines(&plugin, "a")[0].len(), MAX_LINE_BYTES);
        assert!(plugin.texts[&plugin.ids["a"]].bitmap.is_none(), "too wide");
        invoke(
            &mut plugin,
            &mut game,
            "change_text",
            &["a", "short", "end"],
        );
        assert!(plugin.texts[&plugin.ids["a"]].bitmap.is_some());
    }

    #[test]
    fn texts_and_lines_have_a_limit() {
        let (mut game, mut plugin) = plugin_with(&[("a", "")]);
        for _ in 0..MAX_TEXT_BYTES / 24 + 10 {
            let number = plugin.ids["a"];
            // Without an image it takes less time
            plugin.texts.get_mut(&number).unwrap().bitmap = None;
            plugin.texts.get_mut(&number).unwrap().size = (0, 0);
            invoke(&mut plugin, &mut game, "append_line", &["a", ""]);
        }
        assert_eq!(lines(&plugin, "a").len(), MAX_TEXT_BYTES / 24 + 1);
        for number in 0..=MAX_TEXTS {
            let id = number.to_string();
            invoke(&mut plugin, &mut game, "write_text", &[&id, "0", "0", ""]);
        }
        assert_eq!(plugin.texts.len(), MAX_TEXTS);
        plugin.load(&mut game, &b"1,2,,3,255,1,4,b,".repeat(MAX_TEXTS));
        assert_eq!(plugin.texts.len(), MAX_TEXTS + 1);
    }

    /// The original would crash.
    #[test]
    fn ids_in_ids_end() {
        let (mut game, mut plugin) = plugin_with(&[]);
        let deep = "\\x[".repeat(20_000);
        invoke(
            &mut plugin,
            &mut game,
            "write_text",
            &["a", "0", "0", &deep],
        );
        assert_eq!(lines(&plugin, "a"), [""]);
    }

    #[test]
    fn number_in_an_id_leaves_the_backslash() {
        let (mut game, plugin) = plugin_with(&[]);
        game.variables.op(3, Op::Set, 14);
        let text: Vec<char> = "[a\\v[3]b]c".chars().collect();
        let parsed = parse_string_param(&game, &text, 0);
        assert_eq!(parsed, (b"a\\14b".to_vec(), 9));
        // Nothing after the end of the text
        let parsed = parse_string_param(&game, &text[..3], 0);
        assert_eq!(parsed, (b"a\\".to_vec(), 3));
        assert_eq!(parse_string_param(&game, &text, 1), (vec![], 1));
        assert!(plugin.texts.is_empty());
    }

    #[test]
    fn records_that_are_not_complete_are_not_loaded() {
        let (mut game, mut plugin) = plugin_with(&[]);
        plugin.load(&mut game, b"1,2,one\ntwo\x01,3,255,1,4,id\0rest,5,6,7");
        assert_eq!(plugin.ids.keys().collect::<Vec<_>>(), ["id"]);
        assert_eq!(lines(&plugin, "id"), ["one", "two,"]);
        let text = &plugin.texts[&plugin.ids["id"]];
        let numbers = (text.x, text.y, text.color, text.picture_id, text.fixed);
        assert_eq!(numbers, (1, 2, 3, 4, true));
        assert!(plugin.save(&game).is_empty());
    }
}
