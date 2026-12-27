//! The list of switches, variables, items and so on in the debug menu: `src/window_varlist.cpp`.

use super::window::Window;
use crate::engine::actors::Actor;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::system;
use crate::engine::text_draw::Align;
use crate::engine::window_selectable::Selectable;
use crate::gfx::rect::Rect;
use crate::lcf;

const LINE_COUNT: i32 = 10;
const ROW: i32 = 16;

/// `Window_VarList::Mode`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    None,
    Switch,
    Variable,
    Item,
    Troop,
    Map,
    Heal,
    Level,
    CommonEvent,
    MapEvent,
    String,
    Picture,
}

impl Mode {
    /// `GetPrefix`
    pub fn prefix(self) -> &'static str {
        match self {
            Mode::Switch => "Sw",
            Mode::Variable => "Vr",
            Mode::Item => "It",
            Mode::Troop => "Bt",
            Mode::Map => "Mp",
            Mode::CommonEvent => "Ce",
            Mode::MapEvent => "Me",
            Mode::String => "St",
            Mode::Picture => "Pi",
            // The original only asks for the others
            Mode::None | Mode::Heal | Mode::Level => "",
        }
    }

    /// `GetItemCount`: entries that are visible at once
    pub fn item_count(self, show_detail: bool) -> i32 {
        match self {
            Mode::String if show_detail => 5,
            _ => LINE_COUNT,
        }
    }

    /// `GetNumElements`
    pub fn num_elements(self, game: &Game) -> i32 {
        let db = &game.env.db;
        match self {
            Mode::Switch => count(game.switches.size_with_limit()),
            Mode::Variable => count(game.variables.size_with_limit()),
            Mode::Item => count(db.items.len()),
            Mode::Troop => count(db.troops.len()),
            Mode::Map => game.env.tree.maps.last().map_or(0, |map| map.id),
            Mode::CommonEvent => count(db.commonevents.len()),
            Mode::MapEvent => highest_event_id(game),
            Mode::String => string_count(game),
            Mode::Picture => game.pictures.count(),
            _ => -1,
        }
    }
}

fn count(length: usize) -> i32 {
    i32::try_from(length).unwrap_or(i32::MAX)
}

/// `Game_Map::GetHighestEventId`
pub fn highest_event_id(game: &Game) -> i32 {
    let ids = game.map.events.iter().map(|event| event.data.id);
    ids.fold(0, i32::max)
}

/// `Game_Strings::GetSizeWithLimit`
pub fn string_count(game: &Game) -> i32 {
    let last = game.strings.values.keys().next_back().copied();
    let in_database = count(game.env.db.maniac_string_variables.len());
    last.unwrap_or(0).max(in_database)
}

/// What the original shows of bytes that it has cut from a text, maybe in the middle of a
/// character (`Utils::UTF8Next`): a broken character takes the bytes that it looked at with it.
pub fn decode(bytes: &[u8]) -> String {
    let mut text = String::new();
    let mut rest = bytes;
    while let Some(&first) = rest.first() {
        let length = match first {
            0..0x80 => 1,
            0x80..0xc2 => {
                rest = &rest[1..];
                continue;
            }
            0xc2..0xe0 => 2,
            0xe0..0xf0 => 3,
            _ => 4,
        };
        // Fewer bytes than that: the end
        let Some((unit, after)) = rest.split_at_checked(length) else {
            break;
        };
        rest = after;
        if let Ok(unit) = std::str::from_utf8(unit) {
            text.push_str(unit);
        }
    }
    text
}

/// The text with `...` in place of all after `length` bytes. A negative length keeps all.
pub fn shortened(text: &str, length: i32) -> String {
    let bytes = text.as_bytes();
    let length = usize::try_from(length).map_or(bytes.len(), |length| length.min(bytes.len()));
    let mut cut = bytes[..length].to_vec();
    cut.extend_from_slice(b"...");
    decode(&cut)
}

pub struct WindowVarList {
    pub window: Window,
    pub list: Selectable,
    items: [String; LINE_COUNT as usize],
    mode: Mode,
    /// ID of the first entry
    first: i32,
    pub show_detail: bool,
}

impl WindowVarList {
    pub fn new(game: &Game, x: i32, y: i32) -> Self {
        let mut window = Window::new(game, x, y, 224, 176);
        window.create_contents(224 - 16, LINE_COUNT * ROW);
        let mut list = Selectable::new(LINE_COUNT);
        list.index = 0;
        Self {
            window,
            list,
            items: Default::default(),
            mode: Mode::None,
            first: 0,
            show_detail: false,
        }
    }

    /// `GetItemCount`
    pub fn item_count(&self) -> i32 {
        self.mode.item_count(self.show_detail)
    }

    /// `GetItemIndex`: the entry under the cursor
    pub fn item_index(&self) -> i32 {
        self.list.index.wrapping_mul(self.item_count()) / LINE_COUNT
    }

    /// `SetItemIndex`
    pub fn set_item_index(&mut self, index: i32) {
        let index = index.wrapping_mul(LINE_COUNT) / self.item_count();
        self.list.set_index(&mut self.window, index);
    }

    /// `SetMode`
    pub fn set_mode(&mut self, game: &Game, mode: Mode) {
        self.mode = mode;
        self.window.visible = mode != Mode::None;
        self.refresh(game);
    }

    pub fn refresh(&mut self, game: &Game) {
        self.window.clear_contents();
        for index in 0..LINE_COUNT {
            self.draw_item(game, index);
        }
        for index in 0..self.item_count() {
            self.draw_value(game, index);
        }
    }

    fn draw_item(&mut self, game: &Game, index: i32) {
        let y = ROW * index + 2;
        if let Some(contents) = &mut self.window.contents {
            let width = contents.width();
            contents.clear_rect(&Rect::new(0, y, width, ROW));
        }
        let text = &self.items[index as usize];
        let at = (0, y + ROW / 8);
        (self.window).draw_text(game, at, system_color::DEFAULT, text, Align::Left);
    }

    fn draw_value(&mut self, game: &Game, index: i32) {
        let id = self.first.wrapping_add(index);
        if !self.is_valid(game, id) {
            return;
        }
        let y = ROW * index * LINE_COUNT / self.item_count() + 2;
        let right = (self.window.width - 16, y);
        let color_if = |is_marked: bool| {
            if is_marked {
                system_color::CRITICAL
            } else {
                system_color::DEFAULT
            }
        };
        let (color, text) = match self.mode {
            Mode::Switch => {
                let is_on = game.switches.get(id);
                (
                    color_if(!is_on),
                    if is_on { "[ON]" } else { "[OFF]" }.into(),
                )
            }
            Mode::Variable => {
                let value = game.variables.get(id);
                (color_if(value < 0), value.to_string())
            }
            Mode::Item => {
                let value = game.party.item_count(id);
                (color_if(value == 0), value.to_string())
            }
            Mode::Level => match party_actor(game, id - 1) {
                Some(actor) => (system_color::DEFAULT, actor.level().to_string()),
                None => return,
            },
            Mode::String => return self.draw_string(game, id, y),
            Mode::Picture => match game.pictures.get(id).filter(|picture| picture.exists()) {
                Some(picture) => {
                    let data = &picture.data;
                    let text = format!(
                        "{},{}",
                        number(data.current_x, 0),
                        number(data.current_y, 0)
                    );
                    (system_color::HEAL, text)
                }
                None => {
                    let at = ((4 + 2) * 6, y);
                    let color = system_color::DISABLED;
                    (self.window).draw_text(game, at, color, "undefined", Align::Left);
                    return;
                }
            },
            _ => return,
        };
        self.window
            .draw_text(game, right, color, &text, Align::Right);
    }

    /// `DrawStringVarItem`
    fn draw_string(&mut self, game: &Game, id: i32, mut y: i32) {
        const RESERVED: i32 = 4 + 2;
        let value = game.strings.get(id);
        let mut x = RESERVED * 6;
        let mut longest = 32 - RESERVED;
        if game.strings.is_parsed(id) {
            let mark = if self.show_detail { "[JSON]" } else { "[J]" };
            let at = (self.window.width - 16, y);
            let color = system_color::HEAL;
            self.window.draw_text(game, at, color, mark, Align::Right);
        }
        if self.show_detail {
            x = 6;
            y += ROW;
            longest += RESERVED;
        }
        if value.is_empty() {
            let color = system_color::DISABLED;
            (self.window).draw_text(game, (x, y), color, "undefined", Align::Left);
            return;
        }
        // Only the start of a long string is looked at
        let start = value.floor_char_boundary(128);
        let mut value = escape_line_ends(&value[..start]);
        let mut length = value.len();
        if length > longest as usize {
            value = shortened(&value, longest - 3);
            length = longest as usize;
        }
        let critical = system_color::CRITICAL;
        if self.show_detail {
            let gray = system_color::DISABLED;
            self.window.draw_text(game, (x, y), gray, "\"", Align::Left);
            (self.window).draw_text(game, (x + 6, y), critical, &value, Align::Left);
            let end = (x + length as i32 * 6 + 6, y);
            self.window.draw_text(game, end, gray, "\"", Align::Left);
        } else {
            (self.window).draw_text(game, (x, y), critical, &value, Align::Left);
        }
    }

    /// `UpdateList`: the names of the entries from `first` on
    pub fn update_list(&mut self, game: &Game, first: i32) {
        self.first = first;
        self.items = Default::default();
        let db = &game.env.db;
        let maps = &game.env.tree.maps;
        let mut map_at = 0;
        if self.mode == Mode::Map {
            map_at = lower_bound(maps, first);
        }
        let item_count = self.item_count();
        for index in 0..item_count {
            let id = first.wrapping_add(index);
            if !self.is_valid(game, id) {
                continue;
            }
            let mut text = format!("{id:04}: ");
            match self.mode {
                Mode::Switch => {
                    text += lcf::element(&db.switches, id).map_or("", |s| &s.name);
                }
                Mode::Variable => {
                    text += lcf::element(&db.variables, id).map_or("", |v| &v.name);
                }
                Mode::Item => text += lcf::element(&db.items, id).map_or("", |i| &i.name),
                Mode::Troop => text += lcf::element(&db.troops, id).map_or("", |t| &t.name),
                Mode::Map => {
                    if let Some(map) = maps.get(map_at).filter(|map| map.id == id) {
                        text += &map.name;
                        map_at += 1;
                    }
                }
                Mode::Heal if id == 1 => text += "Party",
                Mode::Heal => {
                    if let Some(actor) = party_actor(game, id - 2) {
                        let name = actor.name(&game.env);
                        let (hp, max) = (actor.hp(), actor.max_hp(&game.env));
                        text += &format!("{name} {hp} / {max}");
                    }
                }
                Mode::Level => {
                    if let Some(actor) = party_actor(game, id - 1) {
                        text += actor.name(&game.env);
                    }
                }
                Mode::CommonEvent => {
                    text += lcf::element(&db.commonevents, id).map_or("", |e| &e.name);
                }
                Mode::MapEvent => {
                    if let Some(at) = game.event_index(id) {
                        text += &game.event(at).event.name;
                    }
                }
                Mode::String if self.show_detail => {
                    let names = &db.maniac_string_variables;
                    let name = lcf::element(names, id).map_or("", |name| &name.name);
                    text += if name.is_empty() { "---" } else { name };
                }
                Mode::Picture => {
                    if let Some(picture) = game.pictures.get(id) {
                        if picture.is_window_attached() {
                            text += "[String]";
                        } else if picture.data.name.len() > 14 {
                            text += &shortened(&picture.data.name, 11);
                        } else {
                            text += &picture.data.name;
                        }
                    }
                }
                Mode::None | Mode::String => {}
            }
            self.items[(index * LINE_COUNT / item_count) as usize] = text;
        }
    }

    /// `DataIsValid`
    fn is_valid(&self, game: &Game, id: i32) -> bool {
        match self.mode {
            Mode::None => false,
            Mode::MapEvent => game.event_index(id).is_some(),
            Mode::Heal => id > 0 && id <= count(game.party.actor_ids().count()) + 1,
            Mode::Level => id > 0 && id <= count(game.party.actor_ids().count()),
            mode => id > 0 && id <= mode.num_elements(game),
        }
    }

    /// With the details a string has two rows, and the cursor is around both.
    pub fn update(&mut self, game: &mut Game) {
        let previous = self.list.index;
        self.window.update(game);
        let moves = self.list.update(&mut self.window, &game.input);
        system::play_cursor_moves(game, moves);
        if !self.show_detail {
            return;
        }
        let rows = LINE_COUNT / self.item_count();
        let list = &mut self.list;
        let offset = list.index % rows;
        if offset > 0 {
            if list.index < previous {
                list.index = (list.index - offset).max(0);
            } else if list.index > previous {
                list.index -= offset;
                if list.index + rows < list.item_max {
                    list.index += rows;
                } else if previous != 0 {
                    list.index = 0;
                }
            }
        }
        list.set_index(&mut self.window, list.index);
        self.window.cursor_rect.height *= rows;
    }
}

/// Writes line ends as `\n`. The original goes on one byte too far after each, so a second
/// one right behind it stays.
fn escape_line_ends(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut skips = false;
    for character in text.chars() {
        if skips {
            result.push(character);
            skips = false;
        } else if character == '\n' {
            result.push_str("\\n");
            skips = true;
        } else {
            result.push(character);
        }
    }
    result
}

/// `game_party->GetActors()[index]`
pub fn party_actor(game: &Game, index: i32) -> Option<&Actor> {
    let index = usize::try_from(index).ok()?;
    let id = game.party.actor_ids().nth(index)?;
    game.actors.get(id)
}

/// `{:.0f}` and `{:.1f}` of fmt
pub fn number(value: f64, decimals: usize) -> String {
    if value.is_nan() {
        let is_negative = value.is_sign_negative();
        if is_negative { "-nan" } else { "nan" }.into()
    } else {
        format!("{value:.decimals$}")
    }
}

/// `std::lower_bound`: the first map with this ID or a larger one. Not `partition_point`, which
/// looks at other maps on its way: in a tree that is not sorted it finds another one.
fn lower_bound(maps: &[lcf::MapInfo], map_id: i32) -> usize {
    let (mut first, mut count) = (0, maps.len());
    while count > 0 {
        let half = count / 2;
        if maps[first + half].id < map_id {
            first += half + 1;
            count -= half + 1;
        } else {
            count = half;
        }
    }
    first
}

/// Whether the map tree has a map with this ID, not an area or the root (`IsValidMapId`)
pub fn is_map(game: &Game, map_id: i32) -> bool {
    let maps = &game.env.tree.maps;
    let entry = maps
        .get(lower_bound(maps, map_id))
        .filter(|map| map.id == map_id);
    entry.is_some_and(|map| map.r#type == lcf::TreeMap::MAP_TYPE_MAP)
}
