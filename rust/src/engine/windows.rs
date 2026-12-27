//! Windows with texts that a picture shows (`Show string picture` of the Maniac patch):
//! `src/game_windows.cpp`.
//!
//! The picture with the same ID has an image of the size of the window, and its sprite draws the
//! window into it. The texts are drawn once, when the window is made.

use std::collections::BTreeMap;

use super::file_font;
use super::font::{Font, Ink, Style, Unit};
use super::game::Game;
use super::message::{parse_color, parse_param_list};
use super::output;
use super::pending_message::{Inserter, insert_values};
use super::pictures::{self, ShowParams};
use super::text_draw::{self, exfont_glyph, exfont_glyph_at};
use super::view::cache;
use super::view::window::Window;
use crate::lcf::{self, SaveEasyRpgText, SaveEasyRpgWindow};

/// The original keeps every window up to the largest ID. Here only those that were shown are
/// stored, the others are empty.
#[derive(Default)]
pub struct Windows {
    /// By their place in the list, from 1
    used: BTreeMap<i32, WindowUser>,
    /// Length of the list
    count: i32,
}

/// `Window_User`
#[derive(Default)]
struct WindowUser {
    data: SaveEasyRpgWindow,
    /// Stays when the picture is erased
    window: Option<Window>,
}

/// `WindowParams`; all of it goes into the saved game as it is.
#[derive(Clone, Debug, Default)]
pub struct WindowParams {
    pub show: ShowParams,
    /// The ID has no meaning. A width or height of 0 is calculated.
    pub window: SaveEasyRpgWindow,
}

impl Windows {
    /// `GetWindowPtr`, without those that have no picture yet
    pub fn get(&self, id: i32) -> Option<&Window> {
        self.used.get(&id)?.window.as_ref()
    }

    /// `GetWindow(id).data`, which makes all windows up to this one
    pub fn data_of(&mut self, id: i32) -> &SaveEasyRpgWindow {
        &self.get_mut(id).data
    }

    /// `GetSaveData`
    pub fn save_data(&self) -> Vec<SaveEasyRpgWindow> {
        let data = |id| match self.used.get(&id) {
            Some(user) => user.data.clone(),
            None => empty(id),
        };
        (1..=self.count).map(data).collect()
    }

    /// `GetWindow`: makes all windows up to this one.
    fn get_mut(&mut self, id: i32) -> &mut WindowUser {
        self.count = self.count.max(id);
        self.used.entry(id).or_insert_with(|| WindowUser {
            data: empty(id),
            window: None,
        })
    }

    /// `Erase`
    pub fn erase(&mut self, id: i32) {
        if let Some(user) = self.used.get_mut(&id) {
            user.data = empty(user.data.id);
        }
    }

    /// `SwapWindow`, only for `pictures::swap_picture`
    pub fn swap_window(&mut self, id1: i32, id2: i32) {
        if id1 == id2 {
            return;
        }
        self.count = self.count.max(id1).max(id2);
        let (first, second) = (self.used.remove(&id1), self.used.remove(&id2));
        for (user, id) in [(first, id2), (second, id1)] {
            // Below 1 it is gone
            if let (Some(mut user), 1..) = (user, id) {
                user.data.id = id;
                self.used.insert(id, user);
            }
        }
    }
}

fn empty(id: i32) -> SaveEasyRpgWindow {
    SaveEasyRpgWindow {
        id,
        ..Default::default()
    }
}

/// `SetSaveData`. The pictures have to be there already.
pub fn set_save_data(game: &mut Game, save: Vec<SaveEasyRpgWindow>) {
    game.windows = Windows {
        count: save.len() as i32,
        used: BTreeMap::new(),
    };
    for (place, data) in (1..).zip(save) {
        let picture = game.pictures.get(data.id);
        let is_attached = picture.is_some_and(|picture| picture.is_window_attached());
        let user = WindowUser { data, window: None };
        game.windows.used.insert(place, user);
        if is_attached {
            refresh(game, place);
        }
    }
}

/// `Create`: shows the picture with its window. True if the event has to wait for a frame.
pub fn create(game: &mut Game, id: i32, params: WindowParams) -> bool {
    if !game.pictures.is_possible(id) {
        return false;
    }
    game.windows.get_mut(id).data = SaveEasyRpgWindow {
        id,
        ..params.window
    };
    if pictures::show(game, id, &params.show) {
        return refresh(game, id);
    }
    game.windows.erase(id);
    // The original forgets to say here whether it has to wait
    false
}

/// `Refresh`: makes the window and gives the picture an image for it. True if a file was
/// requested for the first time.
fn refresh(game: &mut Game, place: i32) -> bool {
    let Some(mut user) = game.windows.used.remove(&place) else {
        return false;
    };
    let waits = request(game, &user.data);
    let window = make_window(game, &mut user.data);
    if file_font::tell_error(game) {
        return waits;
    }
    match window {
        Ok(window) => user.window = Some(window),
        Err((width, height)) => {
            game.error(format_args!("Couldn't create {width}x{height} image."));
            return waits;
        }
    }
    let (id, width, height) = (user.data.id, user.data.width, user.data.height);
    game.windows.used.insert(place, user);
    pictures::attach_window(game, id, width, height);
    waits
}

/// `Request`: whether the event has to wait.
fn request(game: &mut Game, data: &SaveEasyRpgWindow) -> bool {
    let mut waits = false;
    for text in &data.texts {
        for name in font_names(text) {
            waits |= !game.images.request("Font", &name);
        }
    }
    if !data.system_name.is_empty() {
        waits |= !game.images.request("System", &data.system_name);
    }
    waits
}

/// All files that can be the font of a text, the best one first
fn font_names(text: &SaveEasyRpgText) -> impl Iterator<Item = String> {
    let (name, bold, italic) = (&text.font_name, text.flags.bold, text.flags.italic);
    let endings = [
        (bold && italic, "-BoldItalic"),
        (bold, "-Bold"),
        (italic, "-Italic"),
        (true, "-Regular"),
        (true, ""),
    ];
    let endings = { endings.into_iter() }.filter(|(is_wanted, _)| *is_wanted && !name.is_empty());
    endings.map(move |(_, ending)| format!("{name}{ending}"))
}

/// The font of a text with its style: one from a file, or that of the game.
fn font(game: &Game, text: &SaveEasyRpgText) -> Font {
    let font = Font::current(&game.env, &game.system.data);
    let mut file = None;
    if !text.font_name.is_empty() {
        let found = font_names(text).find_map(|name| game.files.open_font_with_name(&name).ok());
        let is_found = found.is_some();
        file = found.and_then(|found| {
            let mut files = game.env.fonts.files.borrow_mut();
            files.open(
                game.time,
                found,
                text.font_size,
                text.flags.bold,
                text.flags.italic,
            )
        });
        if file.is_none() {
            let message = match is_found {
                true => "Error loading font",
                false => "Font not found",
            };
            output::warning(format_args!("{message}: {}", text.font_name));
        }
    }
    let font = match file {
        Some(file) => font.with_file(file),
        None => font,
    };
    font.with_style(Style {
        size: text.font_size,
        draw_shadow: text.flags.draw_shadow,
        draw_gradient: text.flags.draw_gradient,
        letter_spacing: text.letter_spacing,
    })
}

/// A part of a line with one color
struct Run {
    color: i32,
    units: Vec<Unit>,
}

/// A text with its font, cut into lines
struct Text {
    font: Font,
    lines: Vec<Vec<Run>>,
}

/// The rest of `Refresh`. The error is a size that no image can have.
fn make_window(game: &Game, data: &mut SaveEasyRpgWindow) -> Result<Window, (i32, i32)> {
    let texts: Vec<Text> = { data.texts.iter() }
        .map(|text| Text {
            font: font(game, text),
            lines: lines(game, &text.text),
        })
        .collect();
    if data.width == 0 || data.height == 0 {
        let (width, height) = needed_size(data, &texts);
        // 16 for the height looks better, but the patch has this one
        let border = match data.flags.border_margin {
            true => (16, 20),
            false => (1, 1),
        };
        if data.width == 0 {
            data.width = width.wrapping_add(border.0);
        }
        if data.height == 0 {
            data.height = height.wrapping_add(border.1);
        }
    }

    let mut window = Window::new(game, 0, 0, data.width, data.height);
    if !data.flags.border_margin {
        (window.border_x, window.border_y) = (0, -3);
    }
    // `Window_Selectable::CreateContents`: at least one line high
    let inside = |size: i32, border: i32| size.saturating_sub(2 * border);
    let size = (
        inside(data.width, window.border_x).max(0),
        inside(data.height, window.border_y).max(16),
    );
    window.create_contents(size.0, size.1);
    let system = match data.system_name.as_str() {
        "" => cache::system_or_black(game, false),
        name => cache::system_with_name(game, name, false),
    };
    let picture = game.pictures.get(data.id);
    window.windowskin = system.clone();
    window.stretch = data.message_stretch == lcf::System::STRETCH_STRETCH;
    window.background_alpha = picture.is_some_and(|picture| picture.data.use_transparent_color);
    if data.message_stretch == lcf::System::STRETCH_EASYRPG_NONE {
        window.back_opacity = 0;
    }
    if !data.flags.draw_frame {
        window.frame_opacity = 0;
    }

    let contents = window.contents.as_mut().ok_or(size)?;
    for (data, text) in data.texts.iter().zip(&texts) {
        let mut x = data.position_x;
        // The patch has the texts 2 pixels lower
        let mut y = data.position_y.wrapping_add(2);
        for line in &text.lines {
            for run in line {
                let ink = Ink::System(&system, run.color);
                let units = run.units.iter().copied();
                let width = text_draw::draw_units(contents, (x, y), &text.font, units, ink);
                x = x.wrapping_add(width);
            }
            x = 0;
            y = y.wrapping_add(line_height(data));
        }
    }
    Ok(window)
}

fn line_height(text: &SaveEasyRpgText) -> i32 {
    text.font_size.wrapping_add(text.line_spacing)
}

/// Width and height of all texts together
fn needed_size(data: &SaveEasyRpgWindow, texts: &[Text]) -> (i32, i32) {
    let (mut width, mut height) = (0, 0);
    for (data, text) in data.texts.iter().zip(texts) {
        let mut x = data.position_x;
        let mut y = data.position_y;
        for line in &text.lines {
            for run in line {
                let size = text_draw::size_of_units(&text.font, run.units.iter().copied());
                x = x.wrapping_add(size.width);
            }
            width = width.max(x);
            x = 0;
            y = y.wrapping_add(line_height(data));
        }
        height = height.max(y.wrapping_sub(data.line_spacing));
    }
    (width, height)
}

/// Inserts the values into a text and cuts it into lines and parts with one color. Other
/// commands than `\C[]` are left out.
fn lines(game: &Game, text: &str) -> Vec<Vec<Run>> {
    let escape = game.env.escape_char;
    let mut lines = Vec::new();
    let mut color = 0;
    for line in read_lines(text) {
        // `PushLine`
        let line: String = line.chars().filter(|c| !c.is_ascii_control()).collect();
        let line = insert_values(game, &line, Inserter::StringPicture);
        let line: Vec<char> = line.chars().collect();
        let mut runs = Vec::new();
        let mut part = Vec::new();
        let end_run = |part: &mut Vec<char>, color, runs: &mut Vec<Run>| {
            let units = units(game, part);
            part.clear();
            if !units.is_empty() {
                runs.push(Run { color, units });
            }
        };
        let mut at = 0;
        while let Some(&character) = line.get(at) {
            if let Some((_, next)) = exfont(game, &line, at) {
                part.extend(&line[at..next]);
                at = next;
                continue;
            }
            at += 1;
            let command = line.get(at).filter(|_| character == escape).copied();
            at += usize::from(command.is_some());
            match command.unwrap_or(character) {
                // Of an inserted string
                '\n' => {
                    end_run(&mut part, color, &mut runs);
                    lines.push(std::mem::take(&mut runs));
                }
                character if character.is_ascii_control() => {}
                character if command.is_some() && character != escape => {
                    end_run(&mut part, color, &mut runs);
                    if matches!(character, 'c' | 'C') {
                        (color, at) = parse_color(game, &line, at);
                    }
                }
                character => part.push(character),
            }
        }
        end_run(&mut part, color, &mut runs);
        lines.push(runs);
    }
    lines
}

/// `Utils::ReadLine`: an empty line at the end does not count.
fn read_lines(text: &str) -> Vec<String> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    lines.pop_if(|last| last.is_empty());
    lines
}

/// `Utils::ExFontNext`: a symbol of the extra font and where the text goes on.
fn exfont(game: &Game, text: &[char], at: usize) -> Option<(u32, usize)> {
    let (&letter, true) = (text.get(at + 1)?, text[at] == '$') else {
        return None;
    };
    if letter == '[' && game.env.is_patch_maniac() {
        let (numbers, next) = parse_param_list(game, text, at + 1);
        return Some((exfont_glyph_at(numbers), next));
    }
    Some((exfont_glyph(letter)?, at + 2))
}

/// `Utils::TextNext` for all of a text without commands
fn units(game: &Game, text: &[char]) -> Vec<Unit> {
    let mut units = Vec::new();
    let mut at = 0;
    while let Some(&character) = text.get(at) {
        let symbol = exfont(game, text, at);
        at = symbol.map_or(at + 1, |(_, next)| next);
        units.push(Unit {
            glyph: symbol.map_or(character.into(), |(glyph, _)| glyph),
            is_exfont: symbol.is_some(),
        });
    }
    units
}
