//! The settings of the player: `src/scene_settings.cpp`.

use super::config_file;
use super::game::Game;
use super::input::Button;
use super::keys;
use super::output;
use super::scene::{self, SceneKind, SceneRequest};
use super::scene_menu::{MENU_HEIGHT, MENU_WIDTH};
use super::scene_state::Scene;
use super::system::{self, Sfx};
use super::view::list::Id;
use super::view::title;
use super::view::window::Window;
use super::view::window_about::WindowAbout;
use super::view::window_command::WindowCommand;
use super::view::window_command_horizontal::WindowCommandHorizontal;
use super::view::window_help::{Animation, WindowHelp};
use super::view::window_input_settings::{MAPPING_LIMIT, WindowInputSettings};
use super::view::window_settings::{Kind, Mode, WindowSettings};
use super::window_number_input::WindowNumberInput;

/// Its number for [`Scene::window`]
const POPUP: usize = 8;

/// Frames at full speed for which four keys are held until a button is reset
const RESET_FRAMES: f64 = 180.0;
/// Frames that a new key is waited for
const ADD_FRAMES: i32 = 180;

/// What lies over the list of options while a value is chosen
enum Popup {
    Number(WindowNumberInput),
    Picker(WindowCommand),
}

impl Popup {
    fn window(&self) -> &Window {
        match self {
            Popup::Number(number) => &number.window,
            Popup::Picker(picker) => &picker.window,
        }
    }
}

pub struct SceneSettings {
    /// What the commands of the main window open
    root: Vec<Mode>,
    /// What is shown
    mode: Mode,
    main: WindowCommand,
    help: WindowHelp,
    options: WindowSettings,
    help2: WindowHelp,
    input: WindowInputSettings,
    input_mode: WindowCommandHorizontal,
    input_help: WindowHelp,
    about: WindowAbout,
    popup: Option<Popup>,
    /// Frames for which four keys are held
    reset_counter: f64,
}

impl SceneSettings {
    pub fn start(game: &mut Game) -> Self {
        if !game.env.db.system.title_name.is_empty() {
            title::create(game);
        }
        let (root, main) = main_window(game);

        let (left, top) = game.env.menu_offset;
        let height = game.env.screen_height;
        let mut help = WindowHelp::new(game, left, 0, MENU_WIDTH, 32);
        help.set_animation(Animation::Loop);
        let options = WindowSettings::new(game, left + 32, 32, MENU_WIDTH - 64, height - 64);
        let bottom = options.window.y + options.window.height;
        let mut help2 = WindowHelp::new(game, left, bottom, MENU_WIDTH, 32);
        help2.set_animation(Animation::Loop);
        let input = WindowInputSettings::new(game, left, 32, MENU_WIDTH, height - 96);
        let commands = ["Add", "Remove", "Reset"].map(String::from).to_vec();
        let mut input_mode = WindowCommandHorizontal::new(game, commands, Some(MENU_WIDTH - 64));
        input_mode.window.x = left + 32;
        input_mode.window.y = height - 32;
        let input_help = WindowHelp::new(game, left, height - 64, MENU_WIDTH, 32);
        let about = WindowAbout::new(game, left, top + 32, MENU_WIDTH, MENU_HEIGHT - 64);

        let mut scene = Self {
            root,
            mode: Mode::None,
            main,
            help,
            options,
            help2,
            input,
            input_mode,
            input_help,
            about,
            popup: None,
            reset_counter: 0.0,
        };
        scene.options.push(game, Mode::Main, -1);
        scene.update_help(game);
        scene.set_mode(game, Mode::Main);
        scene
    }

    fn set_mode(&mut self, game: &mut Game, mode: Mode) {
        if mode == self.mode {
            return;
        }
        self.mode = mode;

        for window in [
            &mut self.main.window,
            &mut self.options.window,
            &mut self.input.window,
            &mut self.input_mode.window,
        ] {
            window.active = false;
            window.visible = false;
        }
        self.input_help.window.visible = false;
        self.help.window.visible = false;
        self.help2.window.visible = false;
        self.about.window.visible = false;
        self.popup = None;

        let show = |window: &mut Window, active: bool| {
            window.visible = true;
            window.active = active;
        };
        match mode {
            Mode::None | Mode::Main => show(&mut self.main.window, true),
            Mode::ButtonOption | Mode::ButtonAdd | Mode::ButtonRemove => {
                self.help.window.visible = true;
                self.input_help.window.visible = true;
                let text = match mode {
                    Mode::ButtonOption => {
                        self.set_input_button(game);
                        show(&mut self.input.window, false);
                        self.input.list.set_index(&mut self.input.window, -1);
                        show(&mut self.input_mode.window, true);
                        self.refresh_actions(game);
                        "Emergency reset: Hold 4 keys and follow instructions"
                    }
                    Mode::ButtonAdd => {
                        self.set_input_button(game);
                        show(&mut self.input.window, false);
                        show(&mut self.input_mode.window, false);
                        "Press a key to bind. To abort the mapping wait 3 seconds"
                    }
                    _ => {
                        show(&mut self.input.window, true);
                        self.input.list.set_index(&mut self.input.window, 0);
                        show(&mut self.input_mode.window, false);
                        "Select the keybinding you want to remove"
                    }
                };
                self.input_help.set_text(game, text);
            }
            Mode::About => self.about.window.visible = true,
            _ => {
                self.help.window.visible = true;
                show(&mut self.options.window, true);
            }
        }
    }

    /// The button of the page
    fn button(&mut self) -> Option<Button> {
        let index = usize::try_from(self.options.frame().arg).ok()?;
        Button::ALL.get(index).copied()
    }

    fn set_input_button(&mut self, game: &Game) {
        if let Some(button) = self.button() {
            self.input.set_button(game, button);
        }
    }

    /// `RefreshInputActionAllowed`: there is a largest number of keys, and some buttons
    /// need one.
    fn refresh_actions(&mut self, game: &Game) {
        let Some(button) = self.button() else {
            return;
        };
        let count = game.player_settings.input.mapping.keys(button).count();
        self.input_mode.set_enabled(game, 0, count < MAPPING_LIMIT);
        let needed = usize::from(keys::is_protected(button));
        self.input_mode.set_enabled(game, 1, count > needed);
    }

    /// Shows the help of the option under the cursor, if the list asks for it.
    fn update_help(&mut self, game: &Game) {
        let Some(index) = self.options.list.take_help() else {
            return;
        };
        let (help, help2) = self.options.help(index);
        self.help.set_text(game, help);
        // Without an option the second window keeps its text
        if !help.is_empty() {
            self.help2.set_text(game, help2);
        }
        self.help2.window.visible = !help2.is_empty();
    }

    fn update_main(&mut self, game: &mut Game) {
        if !game.input.is_triggered(Button::Decision) {
            return;
        }
        let index = usize::try_from(self.main.list.index).ok();
        let Some((index, &mode)) = index.and_then(|i| Some((i, self.root.get(i)?))) else {
            return;
        };
        if !self.main.is_enabled(index) {
            system::se_play_system(game, Sfx::Buzzer);
            return;
        }
        system::se_play_system(game, Sfx::Decision);
        match mode {
            Mode::Language => scene::push(game, SceneRequest::Language),
            Mode::Save => {
                config_file::save(game, false);
            }
            Mode::End => {
                let target = match game.scenes.contains(SceneKind::GameBrowser) {
                    true => SceneKind::GameBrowser,
                    false => SceneKind::Null,
                };
                scene::push(game, SceneRequest::End(target));
            }
            _ => {
                self.set_mode(game, mode);
                self.options.push(game, mode, -1);
                self.update_help(game);
            }
        }
    }

    /// The keys while a number is typed or a value is picked.
    fn update_popup(&mut self, game: &mut Game) {
        let Some(popup) = &mut self.popup else {
            return;
        };
        let Some(option) = self.options.current() else {
            return;
        };
        match popup {
            Popup::Number(number) => {
                if number.update(game) {
                    system::se_play_system(game, Sfx::Cursor);
                }
                if let Kind::Range { min, max } = option.kind {
                    option.current = number.number().clamp(min, max);
                }
            }
            Popup::Picker(picker) => {
                picker.update(game);
                if let Kind::Picker(choices) = &option.kind {
                    let index = usize::try_from(picker.list.index).ok();
                    if let Some(&(value, _, help)) = index.and_then(|i| choices.get(i)) {
                        option.current = value;
                        if picker.list.take_help().is_some() {
                            self.help.set_text(game, help);
                        }
                    }
                }
            }
        }
        self.options.act(game);
        if game.input.is_triggered(Button::Decision) {
            self.options.refresh(game);
            self.update_help(game);
            self.popup = None;
            self.options.window.active = true;
            system::se_play_system(game, Sfx::Decision);
        }
    }

    /// The decision for an option that can be changed
    fn choose(&mut self, game: &mut Game) {
        let Some(option) = self.options.current() else {
            return;
        };
        let (current, kind) = (option.current, option.kind.clone());
        match kind {
            Kind::Plain => {
                self.options.act(game);
                self.options.refresh(game);
                self.update_help(game);
            }
            Kind::Range { min, max } => {
                let mut number = WindowNumberInput::new(game);
                (number.window.width, number.window.height) = (128, 32);
                number.window.create_full_contents();
                number.set_number(game, current);
                number.set_max_digits(game, max.max(1).ilog10() as i32 + 1);
                self.place_popup(&mut number.window);
                number.window.opacity = 255;
                number.window.active = true;
                let help = format!("Input a value from {min} to {max}");
                self.help.set_text(game, &help);
                self.open_popup(game, Popup::Number(number));
            }
            Kind::Picker(choices) => {
                let names = choices.iter().map(|choice| choice.1.to_owned()).collect();
                let mut picker = WindowCommand::new(game, names, None, None);
                self.place_popup(&mut picker.window);
                // The number of the value, also when some before it cannot be picked
                picker.list.set_index(&mut picker.window, current);
                picker.list.take_help();
                self.open_popup(game, Popup::Picker(picker));
            }
        }
    }

    /// In the middle of the list of options and above it
    fn place_popup(&self, window: &mut Window) {
        let options = &self.options.window;
        window.x = options.x + options.width / 2 - window.width / 2;
        window.y = options.y + options.height / 2 - window.height / 2;
        window.z = options.z + 1;
    }

    fn open_popup(&mut self, game: &mut Game, popup: Popup) {
        self.popup = Some(popup);
        self.options.window.active = false;
        game.view.list.add(Id::Window(POPUP));
    }

    /// Left or right goes to the value before or after this one.
    fn step(&mut self, game: &mut Game, step: i32) {
        system::se_play_system(game, Sfx::Cursor);
        let Some(option) = self.options.current() else {
            return;
        };
        if option.action.is_none() {
            return;
        }
        match &option.kind {
            Kind::Plain => {}
            Kind::Range { min, max } => {
                let next = option.current.wrapping_add(step);
                option.current = if next < *min {
                    *max
                } else if next > *max {
                    *min
                } else {
                    next
                };
            }
            Kind::Picker(choices) => {
                let count = choices.len() as i32;
                let old = choices.iter().position(|choice| choice.0 == option.current);
                if let Some(old) = old {
                    let new = (old as i32 + step).rem_euclid(count);
                    option.current = choices[new as usize].0;
                }
            }
        }
        self.options.act(game);
        self.options.refresh(game);
        self.update_help(game);
    }

    fn update_options(&mut self, game: &mut Game) {
        if self.popup.is_some() {
            self.update_popup(game);
            return;
        }
        if game.input.is_triggered(Button::Decision) {
            if self.options.is_current_enabled() {
                system::se_play_system(game, Sfx::Decision);
                self.choose(game);
            } else {
                system::se_play_system(game, Sfx::Buzzer);
            }
        }
        for (button, step) in [(Button::Left, -1), (Button::Right, 1)] {
            if game.input.is_triggered(button) || game.input.is_repeated(button) {
                self.step(game, step);
            }
        }
    }

    fn update_button_option(&mut self, game: &mut Game) {
        if !game.input.is_triggered(Button::Decision) {
            return;
        }
        let arg = self.options.frame().arg;
        match self.input_mode.list.index {
            index @ (0 | 1) => {
                if !self.input_mode.is_enabled(index as usize) {
                    system::se_play_system(game, Sfx::Buzzer);
                } else {
                    system::se_play_system(game, Sfx::Decision);
                    let mode = [Mode::ButtonAdd, Mode::ButtonRemove][index as usize];
                    self.options.push(game, mode, arg);
                    self.update_help(game);
                }
            }
            2 => {
                system::se_play_system(game, Sfx::Decision);
                self.input.reset_mapping(game);
            }
            _ => {}
        }
        self.refresh_actions(game);
    }

    /// Back to the choice of what to do with a button, with its keys as they are now.
    fn finish_mapping(&mut self, game: &mut Game) {
        self.options.pop(game);
        self.update_help(game);
    }

    fn update_button_add(&mut self, game: &mut Game) {
        let button = self.button();
        let down = game.input.keys.count();
        let frame = self.options.frame();
        if frame.waited == ADD_FRAMES {
            self.finish_mapping(game);
            self.input.refresh(game);
            return;
        }
        frame.waited += 1;
        // The keys that have chosen "Add" have to be up first
        if !frame.keys_were_up {
            if down != 0 {
                return;
            }
            frame.keys_were_up = true;
        }
        let key = game.input.keys.iter().next();
        if let Some((button, key)) = button.zip(key) {
            game.player_settings.input.mapping.add(button, key);
            self.finish_mapping(game);
            self.input.refresh(game);
        }
    }

    fn update_button_remove(&mut self, game: &mut Game) {
        if game.input.is_triggered(Button::Decision) {
            self.input.remove_mapping(game);
            system::se_play_system(game, Sfx::Decision);
            self.finish_mapping(game);
        }
    }

    /// `RefreshInputEmergencyReset`: four keys that are held give the buttons back their
    /// keys. True while they are held.
    fn update_emergency_reset(&mut self, game: &mut Game) -> bool {
        if game.input.keys.count() < 4 {
            if self.reset_counter > 0.0 {
                output::info(format_args!("Input emergency reset ended"));
                self.reset_counter = 0.0;
            }
            return false;
        }
        if self.reset_counter == 0.0 {
            output::info(format_args!("Input emergency reset started"));
            output::info(format_args!("Hold the keys for 3 seconds"));
        }
        // By the clock, so frames count less while the game is fast
        let speed = game.player_settings.input.speed(&game.input);
        self.reset_counter += 1.0 / f64::from(speed);
        if self.reset_counter >= RESET_FRAMES {
            if self.input.window.active {
                self.input.list.set_index(&mut self.input.window, 0);
            }
            match self.input.button {
                None => {
                    output::info(format_args!("All buttons reset to default"));
                    let ui = game.player_settings.ui;
                    game.player_settings.input.mapping = keys::Mapping::of(ui);
                }
                Some(button) => {
                    let name = Button::NAMES[button as usize];
                    output::info(format_args!("Button {name} reset to default"));
                    output::info(format_args!("To reset all buttons hold 3 seconds longer"));
                    self.input.reset_mapping(game);
                }
            }
        }
        true
    }
}

/// `CreateMainWindow`
fn main_window(game: &Game) -> (Vec<Mode>, WindowCommand) {
    let mut options = vec![
        (Mode::Video, "Video"),
        (Mode::Audio, "Audio"),
        (Mode::Input, "Input"),
        (Mode::Engine, "Engine"),
        (Mode::License, "License"),
        (Mode::Save, "<Save Settings>"),
    ];
    let below = game.scenes.stack.iter().rev().nth(1);
    let is_at_start =
        below.is_some_and(|below| matches!(below.kind, SceneKind::Title | SceneKind::Language));
    if !game.env.languages.is_empty() && !is_at_start {
        options.insert(3, (Mode::Language, "Language"));
    }
    if game.scenes.contains(SceneKind::Title) {
        options.push((Mode::End, "<Exit Game>"));
    }
    let (root, names): (Vec<_>, Vec<_>) = options
        .into_iter()
        .map(|(mode, name)| (mode, name.to_owned()))
        .unzip();
    let mut main = WindowCommand::new(game, names, None, None);
    main.window.height = 176;
    main.window.x = (game.env.screen_width - main.window.width) / 2;
    main.window.y = (game.env.screen_height - main.window.height) / 2;
    if !game.player_settings.has_audio {
        main.set_enabled(game, 1, false);
    }
    (root, main)
}

impl Scene for SceneSettings {
    fn update(&mut self, game: &mut Game) {
        if self.update_emergency_reset(game) {
            return;
        }
        self.main.update(game);
        self.help.update(game);
        self.help2.update(game);
        self.options.update(game);
        self.update_help(game);
        self.input.update(game);
        self.input_mode.update(game);
        if let Some(index) = self.input_mode.list.take_help() {
            let text = match index {
                0 => "Add a new keybinding",
                1 => "Remove a keybinding",
                _ => "Reset the keybindings to the default",
            };
            self.help.set_text(game, text);
        }

        let mode = self.options.mode();
        self.set_mode(game, mode);

        if game.input.is_triggered(Button::Cancel) && mode != Mode::ButtonAdd {
            system::se_play_system(game, Sfx::Cancel);
            if self.popup.take().is_some() {
                // Back to the value that the page has shown
                if let Some(option) = self.options.current() {
                    option.current = option.original;
                }
                self.options.act(game);
                self.options.window.active = true;
                return;
            }
            self.options.pop(game);
            self.update_help(game);
            let back_to = self.options.mode();
            self.set_mode(game, back_to);
            if back_to == Mode::None {
                scene::pop(game);
            }
        }

        match mode {
            Mode::None | Mode::Save | Mode::End | Mode::About | Mode::Language => {}
            Mode::Main => self.update_main(game),
            Mode::Input
            | Mode::Video
            | Mode::Audio
            | Mode::AudioMidi
            | Mode::License
            | Mode::Engine
            | Mode::ButtonCategory
            | Mode::ButtonsGame
            | Mode::ButtonsEngine
            | Mode::ButtonsDeveloper => self.update_options(game),
            Mode::ButtonOption => self.update_button_option(game),
            Mode::ButtonAdd => self.update_button_add(game),
            Mode::ButtonRemove => self.update_button_remove(game),
        }
    }

    fn window(&self, index: usize) -> Option<&Window> {
        let windows = [
            &self.main.window,
            &self.help.window,
            &self.options.window,
            &self.help2.window,
            &self.input.window,
            &self.input_mode.window,
            &self.input_help.window,
            &self.about.window,
        ];
        match index {
            POPUP => self.popup.as_ref().map(Popup::window),
            _ => windows.get(index).copied(),
        }
    }
}
