//! The main menu: `src/scene_menu.cpp`.

use super::game::Game;
use super::input::Button;
use super::scene::{self, ActorChoice, SceneKind, SceneRequest};
use super::scene_state::Scene;
use super::system::{self, Sfx};
use super::view::window::Window;
use super::view::window_command::WindowCommand;
use super::view::window_gold::WindowGold;
use super::view::window_menustatus::WindowMenuStatus;
use crate::lcf::{SaveActor, SaveSystem};

const COMMAND_WIDTH: i32 = 88;
const GOLD_WIDTH: i32 = 88;
const GOLD_HEIGHT: i32 = 32;
/// `MENU_WIDTH` and `MENU_HEIGHT`: menus have the size of a normal screen.
pub const MENU_WIDTH: i32 = 320;
pub const MENU_HEIGHT: i32 = 240;

pub struct SceneMenu {
    command: WindowCommand,
    gold: WindowGold,
    status: WindowMenuStatus,
    /// What the commands do
    options: Vec<CommandOption>,
}

/// `CommandOptionType`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommandOption {
    Item,
    Skill,
    Equipment,
    Save,
    Status,
    Row,
    Order,
    Wait,
    Settings,
    Debug,
    Quit,
    /// A number that no editor writes: it has the name of `Quit` and does nothing.
    Unknown,
}

impl CommandOption {
    /// The numbers in the database of 2003. The editor writes 1 to 8.
    fn from_number(number: i32) -> Self {
        match number {
            1 => Self::Item,
            2 => Self::Skill,
            3 => Self::Equipment,
            4 => Self::Save,
            5 => Self::Status,
            6 => Self::Row,
            7 => Self::Order,
            8 => Self::Wait,
            9 => Self::Quit,
            100 => Self::Debug,
            101 => Self::Settings,
            _ => Self::Unknown,
        }
    }

    fn name(self, game: &Game) -> String {
        let terms = &game.env.db.terms;
        match self {
            Self::Item => terms.command_item.clone(),
            Self::Skill => terms.command_skill.clone(),
            Self::Equipment => terms.menu_equipment.clone(),
            Self::Save => terms.menu_save.clone(),
            Self::Status => terms.status.clone(),
            Self::Row => terms.row.clone(),
            Self::Order => terms.order.clone(),
            Self::Wait if system::atb_mode(game) == SaveSystem::ATB_MODE_ATB_WAIT => {
                terms.wait_on.clone()
            }
            Self::Wait => terms.wait_off.clone(),
            Self::Settings => "Settings".into(),
            Self::Debug => "Debug".into(),
            Self::Quit | Self::Unknown => terms.menu_quit.clone(),
        }
    }

    fn is_enabled(self, game: &Game) -> bool {
        let party_size = game.party.actor_ids().count();
        match self {
            Self::Save => game.system.data.save_allowed,
            Self::Wait | Self::Quit | Self::Settings | Self::Debug => true,
            Self::Order => party_size > 1,
            _ => party_size > 0,
        }
    }
}

/// The commands of 2000, or those that the database of 2003 names
fn options(game: &Game) -> Vec<CommandOption> {
    use CommandOption::*;
    let env = &game.env;
    let mut options = if env.is_rpg2k() {
        vec![Item, Skill, Equipment, Save]
    } else {
        let numbers = env.db.system.menu_commands.iter();
        let options = numbers.map(|number| CommandOption::from_number(i32::from(*number)));
        options
            .filter(|option| match option {
                Row => env.has_row(),
                Wait => !env.has_rpg2k_battle_system(),
                _ => true,
            })
            .collect()
    };
    if game.player_settings.settings_in_menu {
        options.push(Settings);
    }
    if env.debug_flag {
        options.push(Debug);
    }
    options.push(Quit);
    options
}

impl SceneMenu {
    pub fn start(game: &mut Game) -> Self {
        let (x, y) = game.env.menu_offset;
        let options = options(game);
        let names = options.iter().map(|option| option.name(game)).collect();
        let mut command = WindowCommand::new(game, names, Some(COMMAND_WIDTH), None);
        (command.window.x, command.window.y) = (x, y);
        command.list.set_index(&mut command.window, 0);
        for (index, option) in options.iter().enumerate() {
            if !option.is_enabled(game) {
                command.set_enabled(game, index, false);
            }
        }
        let gold_y = game.env.screen_height - GOLD_HEIGHT - y;
        let gold = WindowGold::new(game, x, gold_y, GOLD_WIDTH, GOLD_HEIGHT);
        let status_width = MENU_WIDTH - COMMAND_WIDTH;
        let mut status =
            WindowMenuStatus::new(game, x + COMMAND_WIDTH, y, status_width, MENU_HEIGHT);
        status.window.active = false;
        Self {
            command,
            gold,
            status,
            options,
        }
    }

    fn option(&self) -> Option<CommandOption> {
        let index = usize::try_from(self.command.list.index).ok()?;
        self.options.get(index).copied()
    }

    fn update_command(&mut self, game: &mut Game) {
        use CommandOption::*;
        if game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
            scene::pop(game);
            return;
        }
        let Some(option) = self
            .option()
            .filter(|_| game.input.is_triggered(Button::Decision))
        else {
            return;
        };
        if option == Unknown {
            return;
        }
        if !option.is_enabled(game) {
            system::se_play_system(game, Sfx::Buzzer);
            return;
        }
        system::se_play_system(game, Sfx::Decision);
        match option {
            Item => scene::push(game, SceneRequest::Item),
            Skill | Equipment | Status | Row => {
                self.command.window.active = false;
                self.status.window.active = true;
                self.status.list.set_index(&mut self.status.window, 0);
            }
            Save => scene::push(game, SceneRequest::Save),
            Order => scene::push(game, SceneRequest::Order),
            Wait => {
                system::toggle_atb_mode(game);
                let index = self.command.list.index as usize;
                self.command.set_text(game, index, option.name(game));
            }
            Settings => scene::push(game, SceneRequest::Settings),
            Debug => scene::push(game, SceneRequest::Debug),
            Quit => scene::push(game, SceneRequest::End(SceneKind::Title)),
            Unknown => {}
        }
    }

    fn update_actor_selection(&mut self, game: &mut Game) {
        if game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
        } else if game.input.is_triggered(Button::Decision) {
            let index = self.status.list.index.max(0) as usize;
            let choice = ActorChoice::of_party(game, index);
            let actor = game.actors.get(choice.actor_id());
            let option = self.option();
            if option == Some(CommandOption::Skill)
                && !actor.is_some_and(|actor| actor.can_act(&game.env))
            {
                system::se_play_system(game, Sfx::Buzzer);
                return;
            }
            system::se_play_system(game, Sfx::Decision);
            match option {
                Some(CommandOption::Skill) => scene::push(game, SceneRequest::Skill(choice)),
                Some(CommandOption::Equipment) => {
                    let equip_index = 0;
                    scene::push(
                        game,
                        SceneRequest::Equip {
                            choice,
                            equip_index,
                        },
                    );
                }
                Some(CommandOption::Status) => scene::push(game, SceneRequest::Status(choice)),
                Some(CommandOption::Row) => {
                    change_row(game, choice.actor_id());
                    self.status.refresh(game);
                }
                _ => {}
            }
        } else {
            return;
        }
        self.command.window.active = true;
        self.status.window.active = false;
        self.status.list.set_index(&mut self.status.window, -1);
    }
}

/// To the front or the back, but never all of the party to the back
fn change_row(game: &mut Game, actor_id: i32) {
    let actors = &game.actors;
    let is_in_front = |id| actors.get(id).is_some_and(|actor| !actor.is_in_back_row());
    let in_front = game.party.actor_ids().filter(|id| is_in_front(*id)).count();
    let Some(actor) = game.actors.get_mut(actor_id) else {
        return;
    };
    // A damaged saved game may have another number: such an actor comes to the front
    if actor.data.row != SaveActor::ROW_TYPE_FRONT {
        actor.data.row = SaveActor::ROW_TYPE_FRONT;
    } else if in_front > 1 {
        actor.data.row = SaveActor::ROW_TYPE_BACK;
    }
}

impl Scene for SceneMenu {
    fn update(&mut self, game: &mut Game) {
        self.command.update(game);
        self.gold.window.update(game);
        self.status.update(game);
        if self.command.window.active {
            self.update_command(game);
        } else if self.status.window.active {
            self.update_actor_selection(game);
        }
    }

    fn window(&self, index: usize) -> Option<&Window> {
        let windows = [&self.command.window, &self.gold.window, &self.status.window];
        windows.get(index).copied()
    }

    fn continue_(&mut self, game: &mut Game, _previous: SceneKind) {
        self.status.refresh(game);
        self.gold.refresh(game);
    }
}
