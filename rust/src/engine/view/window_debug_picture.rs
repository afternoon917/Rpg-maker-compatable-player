//! All that the debug menu tells about a picture: `src/window_debug_picture.cpp`.

use super::window::Window;
use super::window_varlist::{decode, number};
use crate::engine::font::{Font, system_color};
use crate::engine::game::Game;
use crate::engine::text_draw::{self, Align};
use crate::gfx::color::Color;
use crate::gfx::rect::Rect;
use crate::lcf::SavePicture;

const LINE: i32 = 16;
/// Where the values begin
const VALUE_X: i32 = 40;

pub struct WindowDebugPicture {
    pub window: Window,
    picture_id: i32,
}

/// A label and its value in the right color
type Flag = (&'static str, bool);

impl WindowDebugPicture {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        // Larger than the inside of the window
        window.create_contents(width, height);
        Self {
            window,
            picture_id: 0,
        }
    }

    /// `SetPictureId`: draws if it is another picture.
    pub fn set_picture_id(&mut self, game: &mut Game, id: i32) {
        if self.picture_id != id {
            self.picture_id = id;
            self.refresh(game);
        }
    }

    pub fn refresh(&mut self, game: &mut Game) {
        self.window.clear_contents();
        let id = self.picture_id;
        if id <= 0 {
            self.text(game, 0, 0, system_color::DISABLED, "No Selection");
            return;
        }
        if id > game.pictures.count() {
            self.text(game, 0, 0, system_color::CRITICAL, "Invalid ID");
            return;
        }
        let picture = game.pictures.get(id).filter(|picture| picture.exists());
        let Some(picture) = picture else {
            self.text(game, 0, 0, system_color::DISABLED, "Empty");
            return;
        };
        let is_string = picture.is_window_attached();
        let data = picture.data.clone();
        let y = self.draw_picture(game, id, &data, is_string);
        if is_string {
            self.draw_string_window(game, id, y);
        } else {
            self.draw_file(game, &data, y);
        }
    }

    /// What all pictures have. Returns where to go on.
    fn draw_picture(&mut self, game: &Game, id: i32, d: &SavePicture, is_string: bool) -> i32 {
        let kind = if is_string { "String" } else { "Image" };
        let mut y = 0;
        self.dual_line(game, y, ("ID", &id.to_string()), ("Type", kind));
        y += LINE;

        let whole = |value: f64| number(value, 0);
        let pos = format!("{},{}", whole(d.current_x), whole(d.current_y));
        y = self.line(game, y, "Pos", &pos);
        if d.time_left > 0 || d.current_x != d.finish_x || d.current_y != d.finish_y {
            let (x, to_y) = (whole(d.finish_x), whole(d.finish_y));
            let goal = format!("{x},{to_y} ({}f)", d.time_left);
            y = self.line(game, y, "Goal", &goal);
        }

        let mut scale = whole(d.current_magnify);
        let height = d.maniac_current_magnify_height;
        if height != d.current_magnify {
            scale += &format!(" / {}", whole(height));
        }
        scale.push('%');
        let mut trans = whole(d.current_top_trans);
        if d.current_top_trans != d.current_bot_trans {
            trans += &format!("/{}", whole(d.current_bot_trans));
        }
        trans.push('%');
        y = self.dual_line(game, y, ("Scale", &scale), ("Trans", &trans));

        let blend = match d.easyrpg_blend_mode {
            1 => "Multiply",
            2 => "Addition",
            3 => "Overlay",
            _ => "None",
        };
        let layer = format!("M:{} B:{}", d.map_layer, d.battle_layer);
        y = self.dual_line(game, y, ("Blend", blend), ("Layer", &layer));

        let tone = [
            d.current_red,
            d.current_green,
            d.current_blue,
            d.current_sat,
        ]
        .map(whole);
        y = self.line(game, y, "Tone", &tone.join(","));

        if d.effect_mode != SavePicture::EFFECT_NONE {
            let name = match d.effect_mode {
                SavePicture::EFFECT_ROTATION => "Rot",
                SavePicture::EFFECT_WAVE => "Wave",
                SavePicture::EFFECT_MANIAC_FIXED_ANGLE => "Ang",
                _ => "",
            };
            let mut effect = format!("{name} {}", number(d.current_effect_power, 1));
            let turns = [
                SavePicture::EFFECT_ROTATION,
                SavePicture::EFFECT_MANIAC_FIXED_ANGLE,
            ];
            if turns.contains(&d.effect_mode) {
                effect += &format!(" ({})", number(d.current_rotation, 1));
            }
            y = self.line(game, y, "FX", &effect);
        }

        y = self.separator(y);
        let flags = &d.flags;
        let flags: [Flag; 9] = [
            ("Fixed", d.fixed_to_map),
            ("Transparent", d.use_transparent_color),
            ("Tint", flags.affected_by_tint),
            ("Flash", flags.affected_by_flash),
            ("Shake", flags.affected_by_shake),
            ("EraseOnMapChange", flags.erase_on_map_change),
            ("EraseAfterBattle", flags.erase_on_battle_end),
            ("FlipX", d.easyrpg_flip & SavePicture::EASYRPG_FLIP_X != 0),
            ("FlipY", d.easyrpg_flip & SavePicture::EASYRPG_FLIP_Y != 0),
        ];
        y = self.flags(game, y, &flags);
        self.separator(y)
    }

    fn draw_file(&mut self, game: &Game, d: &SavePicture, mut y: i32) {
        let name = d.name.as_bytes();
        let name = match name.len() {
            19.. => format!("...{}", decode(&name[name.len() - 15..])),
            _ => d.name.clone(),
        };
        y = self.line(game, y, "File", &name);
        if d.spritesheet_cols > 1 || d.spritesheet_rows > 1 {
            // Counted from 1 as in the editor
            let cell = format!(
                "#{} ({}x{})",
                d.spritesheet_frame.wrapping_add(1),
                d.spritesheet_cols,
                d.spritesheet_rows
            );
            y = self.line(game, y, "Cell", &cell);
            if d.spritesheet_speed > 0 {
                let kind = if d.spritesheet_play_once {
                    "[Once]"
                } else {
                    "[Loop]"
                };
                let animation = format!("Spd: {} {kind}", d.spritesheet_speed);
                self.line(game, y, "Anim", &animation);
            }
        }
    }

    fn draw_string_window(&mut self, game: &mut Game, id: i32, mut y: i32) {
        let data = game.windows.data_of(id).clone();
        let size = format!("{}x{}", data.width, data.height);
        y = self.line(game, y, "Size", &size);
        let skin = match data.system_name.as_str() {
            "" => "Default",
            name => name,
        };
        y = self.line(game, y, "Skin", skin);
        // Usually only one text for string pictures
        let Some(text) = data.texts.first() else {
            return;
        };
        let font = match text.font_name.as_str() {
            "" => "Sys",
            name => name,
        };
        y = self.line(game, y, "Font", &format!("{font} {}pt", text.font_size));
        let letter = text.letter_spacing.to_string();
        let line = text.line_spacing.to_string();
        y = self.dual_line(game, y, ("LSpc", &letter), ("HSpc", &line));
        let flags: [Flag; 6] = [
            ("Frame", data.flags.draw_frame),
            ("Grad", text.flags.draw_gradient),
            ("Shdw", text.flags.draw_shadow),
            ("Bold", text.flags.bold),
            ("Ital", text.flags.italic),
            ("Marg", data.flags.border_margin),
        ];
        let background = match data.message_stretch {
            0 => "Tile",
            2 => "None",
            _ => "Stretch",
        };
        y = self.line(game, y, "BG", background);
        y = self.flags(game, y, &flags);

        y = self.separator(y);
        let start = text.text.floor_char_boundary(64);
        let mut content = text.text[..start].replace('\n', "\\n");
        if content.len() > 22 {
            let mut cut = content.as_bytes()[..20].to_vec();
            cut.extend_from_slice(b"...");
            content = decode(&cut);
        }
        self.text(game, 0, y, system_color::DEFAULT, "Text:");
        self.text(game, VALUE_X, y, system_color::DEFAULT, &content);
    }

    fn text(&mut self, game: &Game, x: i32, y: i32, color: i32, text: &str) {
        (self.window).draw_text(game, (x, y), color, text, Align::Left);
    }

    /// `DrawLine`
    fn line(&mut self, game: &Game, y: i32, label: &str, value: &str) -> i32 {
        self.text(game, 0, y, system_color::DEFAULT, label);
        self.text(game, VALUE_X, y, system_color::HEAL, value);
        y + LINE
    }

    /// `DrawDualLine`
    fn dual_line(&mut self, game: &Game, y: i32, left: (&str, &str), right: (&str, &str)) -> i32 {
        self.line(game, y, left.0, left.1);
        self.text(game, 110, y, system_color::DEFAULT, right.0);
        self.text(game, 150, y, system_color::HEAL, right.1);
        y + LINE
    }

    /// `DrawSeparator`: a dim line
    fn separator(&mut self, y: i32) -> i32 {
        if let Some(contents) = &mut self.window.contents {
            let line = Rect::new(0, y + 7, contents.width(), 1);
            contents.fill_rect(&line, Color::new(0, 0, 0, 128));
        }
        y + LINE
    }

    /// `DrawFlags`: as many in a row as fit
    fn flags(&mut self, game: &Game, mut y: i32, flags: &[Flag]) -> i32 {
        let font = Font::current(&game.env, &game.system.data);
        let width = self.window.contents_size().0;
        let mut x = 0;
        for &(name, is_on) in flags {
            let w = text_draw::size(&font, name).width + 4;
            if x + w > width {
                x = 0;
                y += LINE;
            }
            let color = if is_on {
                system_color::HEAL
            } else {
                system_color::DISABLED
            };
            self.text(game, x, y, color, &format!("[{name}]"));
            x += w + 12;
        }
        y + LINE
    }
}
