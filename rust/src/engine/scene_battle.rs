//! What the scenes of both kinds of battles share: `src/scene_battle.cpp`, and the parts of
//! `src/scene_battle_rpg2k.cpp` and `src/scene_battle_rpg2k3.cpp` that are the same in both.
//!
//! [`create`] is the constructor of the original: it runs when the battle is wanted, which is
//! before the scene starts. [`Base`] is a field of the scenes in `scene_battle_2k3` and
//! `scene_battle_2k`. As for all scenes, their state is not in the game while one of their
//! functions runs. What the rest of the engine asks the scene for during a battle is therefore
//! in `game.battle` and `game.view.battle`.

use std::collections::VecDeque;

use super::algorithm::{Algorithm, Kind, Target};
use super::async_op::AsyncOp;
use super::auto_battle::{self, AutoBattle};
use super::battle::{self, BattleResult};
use super::battler::{self, BattlerId, Side, Weapon};
use super::enemy_ai::{self, EnemyAi};
use super::game::{Game, InterpreterId};
use super::input::Button;
use super::interpreter::commands_maniac_battle::{self, Hook};
use super::interpreter::{self, BranchTarget, commands_scene};
use super::pending_message::PendingMessage;
use super::scene::{self, SceneKind, SceneRequest};
use super::system::{self, Bgm, Sfx, SystemTransition};
use super::transition::{self, Type};
use super::view::list::Id;
use super::view::window::Window;
use super::view::window_battlestatus::{ChoiceMode, WindowBattleStatus};
use super::view::window_command::WindowCommand;
use super::view::window_help::WindowHelp;
use super::view::window_item::{Filter, WindowItem};
use super::view::window_skill::WindowSkill;
use super::{
    actors, map, message, output, party, pictures, runtime_patches, screen, terms, window_message,
};
use crate::lcf::{self, BattleCommand, Item, Skill, State as BattlerState};

/// `option_command_mov` and `option_command_time`: how far and how many frames the windows with
/// commands move
pub const OPTION_COMMAND_MOVE: i32 = 76;
pub const OPTION_COMMAND_TIME: i32 = 8;

/// `MENU_WIDTH` and `MENU_HEIGHT`
pub const MENU_WIDTH: i32 = 320;
const MENU_HEIGHT: i32 = 240;
/// Of the windows at the bottom
pub const WINDOW_HEIGHT: i32 = 80;

/// `BattleArgs`: what a battle is like
#[derive(Clone, Debug, PartialEq)]
pub struct BattleArgs {
    pub troop_id: i32,
    /// Empty for that of the terrain
    pub background: String,
    pub terrain_id: i32,
    /// `System::BATTLE_FORMATION_...`
    pub formation: i32,
    /// `System::BATTLE_CONDITION_...`
    pub condition: i32,
    pub first_strike: bool,
    pub allow_escape: bool,
    pub on_battle_end: BattleEnd,
}

impl Default for BattleArgs {
    fn default() -> Self {
        Self {
            troop_id: 0,
            background: String::new(),
            terrain_id: 0,
            formation: 0,
            condition: 0,
            first_strike: false,
            allow_escape: true,
            on_battle_end: BattleEnd::Nothing,
        }
    }
}

/// `BattleContinuation`: what happens at the end. The original keeps a function.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BattleEnd {
    /// Of a test battle
    #[default]
    Nothing,
    /// `OnEncounterEnd` of the map, after a random encounter
    Encounter,
    /// The command `Enemy encounter` goes on with one of its branches.
    Event {
        branch: BranchTarget,
        /// Without it a defeat ends the game.
        has_defeat_handler: bool,
    },
}

/// `Scene_Battle::Create`: music and sound change at once, the scene starts later.
pub fn create(game: &mut Game, args: BattleArgs) -> SceneRequest {
    system::clear_message_face(game);
    let data = &mut game.system.data;
    data.before_battle_music.clone_from(&data.current_music);
    system::se_play_system(game, Sfx::BeginBattle);
    let music = game.system.system_bgm(&game.env, Bgm::Battle).clone();
    system::bgm_play(game, &music);

    let battle = &mut game.battle;
    battle.terrain_id = args.terrain_id;
    battle.background_name.clone_from(&args.background);
    battle.condition = args.condition;
    battle.formation = args.formation;
    battle.allow_escape = args.allow_escape;
    battle.is_scene_of_2000 = game.env.has_rpg2k_battle_system();
    SceneRequest::Battle(args)
}

/// `Scene_Battle::State`: what the player chooses, or what goes on
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Start,
    SelectOption,
    SelectActor,
    AutoBattle,
    SelectCommand,
    SelectItem,
    SelectSkill,
    SelectEnemyTarget,
    SelectAllyTarget,
    Battle,
    Victory,
    Defeat,
    Escape,
}

/// `BattleOptionType`, with the numbers of `System::easyrpg_battle_options`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BattleOption {
    Battle = 0,
    AutoBattle = 1,
    Escape = 2,
    Win = 3,
    Lose = 4,
    /// Any other number. It has no text in the window, so all that come after it are at the
    /// place of the one before.
    Unknown = -1,
}

impl BattleOption {
    fn from_number(number: i16) -> Self {
        match number {
            0 => Self::Battle,
            1 => Self::AutoBattle,
            2 => Self::Escape,
            3 => Self::Win,
            4 => Self::Lose,
            _ => Self::Unknown,
        }
    }
}

/// `SceneActionReturn`: whether the next step of the scene is still in this frame
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneAction {
    WaitTillNextFrame,
    ContinueThisFrame,
}

/// The fields of `Scene_Battle`, and those that both kinds of battles have in the original. The
/// windows that the two kinds of battles make themselves are there after `create_ui` of the kind.
pub struct Base {
    pub state: State,
    pub previous_state: State,
    /// `scene_action_substate`: the step in this state
    pub substate: i32,
    /// `battle_action_wait` and `battle_action_min_wait`: frames that the scene still waits, and
    /// how many of them no button shortens
    pub wait: i32,
    pub min_wait: i32,
    resume_from_debug_scene: bool,
    /// Percent
    pub escape_chance: i32,
    pub first_strike: bool,
    /// The actor for whom the player chooses
    pub active_actor: Option<i32>,
    /// Who acts next, in this order
    pub battle_actions: VecDeque<BattlerId>,
    pub default_auto_battle: AutoBattle,
    pub default_enemy_ai: EnemyAi,
    pub battle_options: Vec<BattleOption>,
    pub on_battle_end: BattleEnd,

    pub options_window: WindowCommand,
    pub help_window: WindowHelp,
    pub item_window: WindowItem,
    pub skill_window: WindowSkill,
    pub target_window: WindowCommand,
    pub status_window: WindowBattleStatus,
    pub command_window: WindowCommand,

    /// `Window_Skill::subset`: the only `Skill::r#type` in the window, 0 for all
    pub skill_subset: i32,
    /// `Window_BattleSkill::actor_index`: where the cursor was for each actor of the party
    skill_indexes: [i32; 4],
}

/// The windows that each kind of battles makes itself
pub struct OwnWindows {
    pub target: WindowCommand,
    pub status: WindowBattleStatus,
    pub command: WindowCommand,
}

/// What the scene does after the player has chosen something: the virtual functions that
/// `Scene_Battle` calls
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// Nothing (a buzzer)
    Stay,
    /// `SetState`
    State(State),
    /// `SetState(State_SelectAllyTarget)`, and then everybody can be chosen in the status window
    SelectAlly,
    /// `ActionSelectedCallback`: the active actor has an algorithm.
    ActionSelected,
}

/// `Start` of both kinds of battles, before the windows. Returns the algorithms that choose for
/// those who have no own one, `None` if there is no such troop: then the battle has ended.
pub fn start(game: &mut Game, args: &BattleArgs) -> Option<(AutoBattle, EnemyAi)> {
    // A test battle: nobody has shown anything yet
    if !game.scenes.contains(SceneKind::Map) {
        screen::init_graphics(game);
        pictures::init_graphics(game);
    }
    // A flash of the map ends
    game.screen.flash_once([0; 3], 0, 0);

    let db = game.env.db.clone();
    let Some(troop) = lcf::element(&db.troops, args.troop_id) else {
        output::warning(format_args!("Invalid Monster Party ID {}", args.troop_id));
        end_battle(game, BattleResult::Victory, args.on_battle_end);
        return None;
    };
    // In a test the options come before the database
    let numbers = [
        db.system.easyrpg_default_actorai,
        db.system.easyrpg_default_enemyai,
    ];
    let options = [
        &game.player_settings.auto_battle,
        &game.player_settings.enemy_ai,
    ];
    let is_free =
        |kind: usize| numbers[kind] == -1 || (game.env.debug_flag && !options[kind].is_empty());
    let auto_battle = if is_free(0) {
        let mut all = AutoBattle::ALL.into_iter();
        all.find(|one| one.name() == options[0]).unwrap_or_default()
    } else {
        auto_battle_of(numbers[0], AutoBattle::default())
    };
    let enemy_ai = if is_free(1) {
        let mut all = EnemyAi::ALL.into_iter();
        all.find(|one| one.name() == options[1]).unwrap_or_default()
    } else {
        enemy_ai_of(numbers[1], EnemyAi::default())
    };
    output::debug(format_args!(
        "Starting battle {} ({}): algos=({}/{})",
        args.troop_id,
        troop.name,
        auto_battle.name(),
        enemy_ai.name()
    ));
    battle::init(game, args.troop_id);
    Some((auto_battle, enemy_ai))
}

/// The algorithm with this number of the database, `default` for -1. The original also crashes
/// for numbers that do not exist.
pub fn auto_battle_of(number: i32, default: AutoBattle) -> AutoBattle {
    let index = usize::try_from(number).ok();
    let found = index.and_then(|index| AutoBattle::ALL.get(index));
    found.copied().unwrap_or(default)
}

/// As [`auto_battle_of`] for enemies
pub fn enemy_ai_of(number: i32, default: EnemyAi) -> EnemyAi {
    let index = usize::try_from(number).ok();
    let found = index.and_then(|index| EnemyAi::ALL.get(index));
    found.copied().unwrap_or(default)
}

impl Base {
    /// `CreateUi` and `InitEscapeChance`. `make_windows` makes the windows of the kind of
    /// battles; it gets the one with the options.
    pub fn new(
        game: &mut Game,
        args: &BattleArgs,
        (default_auto_battle, default_enemy_ai): (AutoBattle, EnemyAi),
        make_windows: impl FnOnce(&mut Game, &WindowCommand) -> OwnWindows,
    ) -> Self {
        let (menu_x, menu_y) = game.env.menu_offset;
        let bottom_y = menu_y + MENU_HEIGHT - WINDOW_HEIGHT;
        let (battle_options, options_window) = Self::create_options(game);

        let mut help_window = WindowHelp::new(game, menu_x, menu_y, MENU_WIDTH, 32);
        help_window.window.visible = false;
        let mut item_window = WindowItem::new(game, menu_x, bottom_y, MENU_WIDTH, WINDOW_HEIGHT);
        item_window.refresh(game);
        item_window.list.set_index(&mut item_window.window, 0);
        item_window.update_help(game, &mut help_window);
        // No actor yet, so this window makes the help empty again.
        let skill_window = WindowSkill::new(game, menu_x, bottom_y, MENU_WIDTH, WINDOW_HEIGHT, 0);
        help_window.set_text(game, "");
        for index in 0..4 {
            game.view.list.add(Id::Window(index));
        }
        window_message::create_in_battle(game);

        let own = make_windows(game, &options_window);
        let mut base = Self {
            state: State::Start,
            previous_state: State::Start,
            substate: 0,
            wait: 0,
            min_wait: 0,
            resume_from_debug_scene: false,
            escape_chance: 0,
            first_strike: args.first_strike,
            active_actor: None,
            battle_actions: VecDeque::new(),
            default_auto_battle,
            default_enemy_ai,
            battle_options,
            on_battle_end: args.on_battle_end,
            options_window,
            help_window,
            item_window,
            skill_window,
            target_window: own.target,
            status_window: own.status,
            command_window: own.command,
            skill_subset: 0,
            skill_indexes: [0; 4],
        };
        base.init_escape_chance(game);
        base
    }

    /// `CreateOptions`: also the window
    pub fn create_options(game: &Game) -> (Vec<BattleOption>, WindowCommand) {
        let db = &game.env.db;
        let numbers = db.system.easyrpg_battle_options.iter();
        let options: Vec<_> = numbers.map(|n| BattleOption::from_number(*n)).collect();
        let texts = options.iter().filter_map(|option| match option {
            BattleOption::Battle => Some(db.terms.battle_fight.clone()),
            BattleOption::AutoBattle => Some(db.terms.battle_auto.clone()),
            BattleOption::Escape => Some(db.terms.battle_escape.clone()),
            BattleOption::Win => Some("Win".to_owned()),
            BattleOption::Lose => Some("Lose".to_owned()),
            BattleOption::Unknown => None,
        });
        let width = Some(OPTION_COMMAND_MOVE);
        let mut command = WindowCommand::new(game, texts.collect(), width, None);
        let (menu_x, menu_y) = game.env.menu_offset;
        command.window.height = WINDOW_HEIGHT;
        command.window.x = menu_x;
        command.window.y = menu_y + MENU_HEIGHT - WINDOW_HEIGHT;
        (options, command)
    }

    /// `CreateOptions` for an event that has changed them. The original does it in the middle of
    /// the command, so this has to be called behind everything that can run events.
    pub fn renew_options(&mut self, game: &mut Game) {
        if std::mem::take(&mut game.battle.options_changed) {
            (self.battle_options, self.options_window) = Self::create_options(game);
            game.view.list.add(Id::Window(0));
        }
    }

    /// `ManiacProcessSubEvents`: true while the event of a hook runs. It does not hold up the end
    /// of a battle.
    pub fn process_sub_events(&mut self, game: &mut Game) -> bool {
        let is_ending = matches!(self.state, State::Victory | State::Defeat);
        let is_running = !is_ending && commands_maniac_battle::process_sub_events(game);
        self.renew_options(game);
        is_running
    }

    /// `InitEscapeChance`
    pub fn init_escape_chance(&mut self, game: &Game) {
        let enemies = f64::from(battle::average_agility(game, Side::Enemies));
        let actors = f64::from(battle::average_agility(game, Side::Allies));
        let base = (100.0 * enemies / actors).round_ties_even() as i64 as i32;
        self.escape_chance = 150_i32.wrapping_sub(base).clamp(0, 100);
    }

    /// `TryEscape`. Takes a random number if the chance decides.
    pub fn try_escape(&mut self, game: &mut Game) -> bool {
        if self.first_strike
            || game.battle.interpreter.force_flee_enabled
            || game.rand.percent_chance(self.escape_chance)
        {
            return true;
        }
        self.escape_chance += 10;
        false
    }

    /// `SetState`. Battles of 2003 do more for some states.
    pub fn set_state(&mut self, state: State) {
        self.previous_state = std::mem::replace(&mut self.state, state);
        self.substate = 0;
    }

    /// Does what the player has chosen. Returns the battler for `ActionSelectedCallback`, which is
    /// not the same in both kinds of battles.
    pub fn follow(&mut self, game: &Game, next: Next) -> Option<BattlerId> {
        match next {
            Next::Stay => {}
            Next::State(state) => self.set_state(state),
            Next::SelectAlly => {
                self.set_state(State::SelectAllyTarget);
                self.status_window.set_choice_mode(game, ChoiceMode::All);
            }
            Next::ActionSelected => return self.active_battler(),
        }
        None
    }

    /// `SetWait`
    pub fn set_wait(&mut self, min_wait: i32, max_wait: i32) {
        (self.min_wait, self.wait) = (max_wait.wrapping_sub(min_wait), max_wait);
    }

    /// `CheckWait`: true if the scene does not wait any more. The button Cancel stops the time,
    /// others shorten it.
    pub fn check_wait(&mut self, game: &Game) -> bool {
        if self.wait <= 0 {
            return true;
        }
        if game.input.is_pressed(Button::Cancel) {
            return false;
        }
        self.wait -= 1;
        if self.wait > self.min_wait {
            return false;
        }
        let is_shortened =
            game.input.is_pressed(Button::Decision) || game.input.is_pressed(Button::Shift);
        if !is_shortened && self.wait > 0 {
            return false;
        }
        self.wait = 0;
        true
    }

    /// Whether the scene of the debugger has ended, which goes on in the middle of the frame in
    /// which it was called
    pub fn resumes_from_debug_scene(&mut self) -> bool {
        std::mem::take(&mut self.resume_from_debug_scene)
    }

    /// Whether the player calls the debugger. Then nothing else goes on in this frame.
    pub fn is_debug_scene_called(&mut self, game: &mut Game) -> bool {
        let is_called = game.input.is_triggered(Button::DebugMenu) && call_debug(game);
        self.resume_from_debug_scene |= is_called;
        is_called
    }

    /// `UpdateEvents`: false if an event has ended the battle.
    pub fn update_events(&mut self, game: &mut Game) -> bool {
        // A window can have changed a variable since the last frame, and the interpreter does it
        // when it stops to wait for a key
        runtime_patches::update_scaling(game);
        interpreter::update(game, InterpreterId::Battle, true);
        runtime_patches::update_scaling(game);
        self.renew_options(game);
        self.status_window.refresh(game);
        if game.battle.interpreter.force_flee_enabled && self.state != State::Escape {
            self.set_state(State::Escape);
        }

        let request = game.scenes.take_requested_scene(SceneKind::Battle);
        if let Some(request @ (SceneRequest::Gameover | SceneRequest::Settings)) = request {
            scene::push(game, request);
        }
        match game.battle.interpreter.interpreter.async_op.clone() {
            Some(AsyncOp::TerminateBattle { result }) => {
                let result = match result {
                    0 => BattleResult::Victory,
                    1 => BattleResult::Escape,
                    2 => BattleResult::Defeat,
                    _ => BattleResult::Abort,
                };
                self.end_battle(game, result);
                false
            }
            Some(op) => !scene::check_scene_exit(game, &op),
            None => true,
        }
    }

    /// `UpdateTimers`: false if one of them has just come to its end, which ends the battle.
    pub fn update_timers(&mut self, game: &mut Game) -> bool {
        let before = [0, 1].map(|which| game.party.timer_seconds(which));
        party::update_timers(game);
        let after = [0, 1].map(|which| game.party.timer_seconds(which));
        let has_ended = |which: usize| before[which] > 0 && after[which] == 0;
        if has_ended(0) || has_ended(1) {
            self.end_battle(game, BattleResult::Abort);
            return false;
        }
        true
    }

    /// `CheckBattleEndConditions`. Takes a random number if there still is an enemy.
    pub fn check_battle_end_conditions(&mut self, game: &mut Game) -> bool {
        let end = if self.state == State::Defeat || battle::check_lose(game) {
            State::Defeat
        } else if self.state == State::Victory || battle::check_win(game) {
            State::Victory
        } else {
            return false;
        };
        if self.state != end {
            self.set_state(end);
        }
        true
    }

    /// `ResetWindows`: none of them is active or, with `make_invisible`, visible.
    pub fn reset_windows(&mut self, make_invisible: bool) {
        for window in [
            &mut self.options_window.window,
            &mut self.status_window.window,
            &mut self.command_window.window,
            &mut self.target_window.window,
            &mut self.item_window.window,
            &mut self.skill_window.window,
        ] {
            window.active = false;
            window.visible &= !make_invisible;
        }
        self.help_window.window.visible &= !make_invisible;
    }

    pub fn set_command_cursor(&mut self, index: i32) {
        let command = &mut self.command_window;
        command.list.set_index(&mut command.window, index);
    }

    pub fn set_target_cursor(&mut self, index: i32) {
        let target = &mut self.target_window;
        target.list.set_index(&mut target.window, index);
    }

    pub fn set_status_cursor(&mut self, index: i32) {
        let status = &mut self.status_window;
        status.list.set_index(&mut status.window, index);
    }

    /// `UpdateUi`. The original does not look at what a message wants afterwards.
    pub fn update_ui(&mut self, game: &mut Game) {
        self.options_window.update(game);
        self.status_window.update(game);
        self.command_window.update(game);
        self.help_window.update(game);
        self.item_window.update(game);
        self.item_window.update_help(game, &mut self.help_window);
        self.skill_window.update(game);
        self.skill_window.update_help(game, &mut self.help_window);
        self.target_window.update(game);
        message::update(game);
    }

    /// `IsWindowMoving`
    pub fn is_window_moving(&self) -> bool {
        self.options_window.window.is_moving()
            || self.status_window.window.is_moving()
            || self.command_window.window.is_moving()
    }

    /// The enemy under the cursor of the target window, for `enemy_selected`
    pub fn target_enemy(&self, game: &Game) -> Option<BattlerId> {
        let index = usize::try_from(self.target_window.list.index).ok()?;
        let enemies = battle::active_battlers(game, Side::Enemies);
        enemies.get(index).copied()
    }

    /// `EnemySelected`: gives the active actor an algorithm.
    pub fn enemy_selected(&mut self, game: &mut Game) -> Next {
        let Some(target) = self.target_enemy(game) else {
            return Next::Stay;
        };
        if self.previous_state == State::SelectCommand
            && let Some(source) = self.active_battler()
        {
            let algorithm = Algorithm::normal(game, source, Target::One(target));
            game.battler_data_mut(source).set_algorithm(algorithm);
            system::se_play_system(game, Sfx::Decision);
            return Next::ActionSelected;
        }
        self.use_on(game, target, "EnemySelected")
    }

    /// `AllySelected`
    pub fn ally_selected(&mut self, game: &mut Game) -> Next {
        let index = usize::try_from(self.status_window.list.index).ok();
        let actor_id = index.and_then(|index| game.party.actor_id(index));
        match actor_id.filter(|id| game.actors.get(*id).is_some()) {
            Some(actor_id) => self.use_on(game, BattlerId::Actor(actor_id), "AllySelected"),
            None => Next::Stay,
        }
    }

    /// The common part of `EnemySelected` and `AllySelected`: the chosen skill or item
    fn use_on(&mut self, game: &mut Game, target: BattlerId, caller: &str) -> Next {
        let Some(source) = self.active_battler() else {
            return Next::Stay;
        };
        let db = game.env.db.clone();
        let to = Target::One(target);
        let algorithm = match self.previous_state {
            State::SelectSkill => {
                let Some(skill) = self.skill_window.skill(game) else {
                    return Next::Stay;
                };
                Algorithm::skill(game, source, to, skill, None)
            }
            State::SelectItem => {
                let Some(item) = lcf::element(&db.items, self.item_window.item_id()) else {
                    return Next::Stay;
                };
                if !has_skill(item) {
                    Algorithm::item(game, source, to, item)
                } else if let Some(skill) = lcf::element(&db.skills, item.skill_id) {
                    Algorithm::skill(game, source, to, skill, Some(item))
                } else {
                    output::warning(format_args!(
                        "{caller}: Item {} references invalid skill {}",
                        item.id, item.skill_id
                    ));
                    return Next::Stay;
                }
            }
            _ => return Next::Stay,
        };
        game.battler_data_mut(source).set_algorithm(algorithm);
        system::se_play_system(game, Sfx::Decision);
        Next::ActionSelected
    }

    /// `AttackSelected` of battles of 2000. In those of 2003 the player always chooses an enemy.
    pub fn attack_selected(&mut self, game: &mut Game) -> Next {
        system::se_play_system(game, Sfx::Decision);
        let Some(source) = self.active_battler() else {
            return Next::Stay;
        };
        if !(game.battler(source)).has_attack_all(&game.env, Weapon::All) {
            return Next::State(State::SelectEnemyTarget);
        }
        let algorithm = Algorithm::normal(game, source, Target::Party(Side::Enemies));
        game.battler_data_mut(source).set_algorithm(algorithm);
        Next::ActionSelected
    }

    pub fn defend_selected(&mut self, game: &mut Game) -> Next {
        system::se_play_system(game, Sfx::Decision);
        self.choose(game, Algorithm::defend)
    }

    /// Gives the active actor an algorithm that needs nothing else.
    pub fn choose(&mut self, game: &mut Game, make: impl FnOnce(BattlerId) -> Algorithm) -> Next {
        let Some(source) = self.active_battler() else {
            return Next::Stay;
        };
        game.battler_data_mut(source).set_algorithm(make(source));
        Next::ActionSelected
    }

    pub fn item_selected(&mut self, game: &mut Game) -> Next {
        let db = game.env.db.clone();
        let item = lcf::element(&db.items, self.item_window.item_id());
        let (Some(item), Some(actor_id)) = (item, self.active_actor) else {
            system::se_play_system(game, Sfx::Buzzer);
            return Next::Stay;
        };
        if !is_item_enabled(game, item.id, actor_id) {
            system::se_play_system(game, Sfx::Buzzer);
            return Next::Stay;
        }
        system::se_play_system(game, Sfx::Decision);

        match item.r#type {
            Item::TYPE_WEAPON..=Item::TYPE_ACCESSORY | Item::TYPE_SPECIAL => {
                let Some(skill) = lcf::element(&db.skills, item.skill_id) else {
                    output::warning(format_args!(
                        "ItemSelected: Item {} references invalid skill {}",
                        item.id, item.skill_id
                    ));
                    return Next::Stay;
                };
                self.assign_skill(game, skill, Some(item))
            }
            Item::TYPE_MEDICINE if item.entire_party => {
                let source = BattlerId::Actor(actor_id);
                let to = Target::Party(Side::Allies);
                let algorithm = Algorithm::item(game, source, to, item);
                game.battler_data_mut(source).set_algorithm(algorithm);
                Next::ActionSelected
            }
            Item::TYPE_MEDICINE => Next::SelectAlly,
            Item::TYPE_SWITCH => {
                let source = BattlerId::Actor(actor_id);
                let algorithm = Algorithm::item(game, source, Target::None, item);
                game.battler_data_mut(source).set_algorithm(algorithm);
                Next::ActionSelected
            }
            _ => Next::Stay,
        }
    }

    pub fn skill_selected(&mut self, game: &mut Game) -> Next {
        let db = game.env.db.clone();
        let skill_id = self.skill_window.skill(game).map_or(0, |skill| skill.id);
        let skill = lcf::element(&db.skills, skill_id);
        match skill.filter(|_| self.skill_window.is_enabled(game, skill_id)) {
            Some(skill) => {
                system::se_play_system(game, Sfx::Decision);
                self.assign_skill(game, skill, None)
            }
            None => {
                system::se_play_system(game, Sfx::Buzzer);
                Next::Stay
            }
        }
    }

    pub fn assign_skill(&mut self, game: &mut Game, skill: &Skill, item: Option<&Item>) -> Next {
        let Some(source) = self.active_battler() else {
            return Next::Stay;
        };
        let target = match (skill.r#type, skill.scope) {
            (Skill::TYPE_TELEPORT | Skill::TYPE_ESCAPE | Skill::TYPE_SWITCH, _) => Target::None,
            (_, Skill::SCOPE_ENEMY) => return Next::State(State::SelectEnemyTarget),
            (_, Skill::SCOPE_ALLY) => return Next::SelectAlly,
            (_, Skill::SCOPE_ENEMIES) => Target::Party(Side::Enemies),
            (_, Skill::SCOPE_SELF) => Target::One(source),
            (_, Skill::SCOPE_PARTY) => Target::Party(Side::Allies),
            _ => return Next::Stay,
        };
        let algorithm = Algorithm::skill(game, source, target, skill, item);
        game.battler_data_mut(source).set_algorithm(algorithm);
        Next::ActionSelected
    }

    pub fn active_battler(&self) -> Option<BattlerId> {
        self.active_actor.map(BattlerId::Actor)
    }

    /// An enemy chooses what it does.
    pub fn choose_enemy_action(&self, game: &mut Game, index: usize) {
        if !enemy_ai::set_state_restricted_action(game, index) {
            let number = game.battle.enemies[index].db(&game.env).easyrpg_enemyai;
            let ai = enemy_ai_of(number, self.default_enemy_ai);
            enemy_ai::set_enemy_ai_action(game, index, ai);
        }
    }

    /// The computer chooses what an actor does.
    pub fn choose_actor_action(&self, game: &mut Game, actor_id: i32) {
        let actor = lcf::element(&game.env.db.actors, actor_id);
        let number = actor.map_or(-1, |actor| actor.easyrpg_actorai);
        let ai = auto_battle_of(number, self.default_auto_battle);
        auto_battle::set_auto_battle_action(game, actor_id, ai);
    }

    /// `ActionSelectedCallback`. Takes a random number for an action without a single target.
    pub fn action_selected(&mut self, game: &mut Game, battler: BattlerId) {
        if let Some(action) = game.battler_data(battler).algorithm.as_ref() {
            let (kind, id) = action.action_type_and_id();
            let (single, party) = (
                action.original_single_target(),
                action.original_party_target(),
            );
            // 1 for one actor, 2 for all, 3 for one enemy and 4 for all. The original crashes
            // without any target; that is 0 here.
            let target = match (single, party) {
                (Some(target), _) => 1 + 2 * i32::from(target.is_enemy()),
                (None, Some(side)) => {
                    battle::random_active_battler(game, side);
                    2 + 2 * i32::from(side == Side::Enemies)
                }
                (None, None) => 0,
            };
            if game.env.is_patch_maniac() {
                let index = single.map_or(0, |target| battler::party_index(game, target));
                let values = [kind, id, target, index];
                commands_maniac_battle::run_hook(game, Hook::Targetting, battler, &values);
                self.renew_options(game);
            }
        }
        if game.battler_data(battler).algorithm.is_none() {
            let who = game.battler(battler);
            output::warning(format_args!(
                "ActionSelectedCallback: Invalid action for battler {} ({})",
                who.id(),
                who.name(&game.env)
            ));
            output::warning(format_args!("Please report a bug!"));
        }
        self.battle_actions.push_back(battler);
    }

    /// `RemoveCurrentAction`
    pub fn remove_current_action(&mut self, game: &mut Game) {
        if let Some(battler) = self.battle_actions.pop_front() {
            game.battler_data_mut(battler).algorithm = None;
        }
    }

    /// `EndBattle`: the scene leaves the stack.
    pub fn end_battle(&mut self, game: &mut Game, result: BattleResult) {
        end_battle(game, result, std::mem::take(&mut self.on_battle_end));
    }

    /// `Continue`: the scene above it has ended.
    pub fn continue_(&mut self, game: &mut Game, _previous: SceneKind) {
        // It could have changed the actors.
        self.status_window.refresh(game);
    }

    /// The window with the items opens for an actor.
    pub fn open_items(&mut self, game: &mut Game, actor_id: Option<i32>) {
        self.item_window.window.visible = true;
        self.item_window.window.active = true;
        self.help_window.window.visible = true;
        if let Some(actor_id) = actor_id {
            self.show_items(game, actor_id);
        }
    }

    /// The window with the skills opens for an actor. The cursor goes to the last skill of the
    /// actor with this place in the party, but not after the choice of a target.
    pub fn open_skills(&mut self, game: &mut Game, actor_id: Option<i32>, place: i32) {
        self.skill_window.window.active = true;
        if let Some(actor_id) = actor_id {
            self.show_skills(game, actor_id);
        }
        if self.previous_state == State::SelectCommand {
            self.restore_skill_index(place);
        }
        self.skill_window.window.visible = true;
        self.help_window.window.visible = true;
        // `SetHelpWindow`
        let skills = &mut self.skill_window;
        skills.list.request_help(&skills.window);
        skills.update_help(game, &mut self.help_window);
    }

    /// `SetActor` and `Refresh` of the window with the items: also the equipment of the actor
    /// that has a skill is in it.
    pub fn show_items(&mut self, game: &Game, actor_id: i32) {
        let equipment = game.actors.get(actor_id).into_iter().flat_map(|actor| {
            let items = (1..=5).filter_map(|slot| actor.equipment(&game.env, slot));
            items.filter(|item| item.use_skill).map(|item| item.id)
        });
        self.item_window.equipment = equipment.collect();
        let filter = Filter {
            includes: |item_id, is_empty| item_id > 0 || (is_empty && item_id == 0),
            enables: |item_id| is_item_enabled(game, item_id, actor_id),
        };
        self.item_window.refresh_with(game, filter);
        self.item_window.update_help(game, &mut self.help_window);
    }

    /// `SetActor` of the window with the skills: those of `skill_subset`.
    ///
    /// The window shows all skills that the actor has, so it has no others meanwhile.
    pub fn show_skills(&mut self, game: &mut Game, actor_id: i32) {
        let new = WindowSkill::new(game, 0, 0, 32, 32, actor_id);
        let old = std::mem::replace(&mut self.skill_window, new);
        self.skill_window.window = old.window;
        self.skill_window.list = old.list;

        // All in battles of 2000
        let subset = self.skill_subset;
        let is_all = game.env.is_rpg2k() || subset == 0;
        let db = game.env.db.clone();
        let Some(actor) = game.actors.get_mut(actor_id).filter(|_| !is_all) else {
            self.skill_window.refresh(game);
            return;
        };
        let all = actor.data.skills.clone();
        actor.data.skills.retain(|id| {
            let skill = lcf::element(&db.skills, i32::from(*id));
            if skill.is_none() {
                output::warning(format_args!("Window Skill: Invalid skill ID {id}"));
            }
            skill.is_some_and(|skill| skill.r#type == subset)
        });
        self.skill_window.refresh(game);
        if let Some(actor) = game.actors.get_mut(actor_id) {
            actor.data.skills = all;
        }
    }

    /// `SaveActorIndex` for the actor with this place in the party
    pub fn save_skill_index(&mut self, place: i32) {
        let place = usize::try_from(place).ok();
        if let Some(index) = place.and_then(|place| self.skill_indexes.get_mut(place)) {
            *index = self.skill_window.list.index;
        }
    }

    /// `RestoreActorIndex`
    pub fn restore_skill_index(&mut self, place: i32) {
        let place = usize::try_from(place).ok();
        if let Some(index) = place.and_then(|place| self.skill_indexes.get(place)) {
            let skills = &mut self.skill_window;
            skills.list.set_index(&mut skills.window, *index);
        }
    }
}

/// `SubskillSelected`: the kind of skills of a command. The commands with a lower number that
/// also have their own kind come before it.
pub fn subskill_type(commands: &[BattleCommand], command_id: i32) -> i32 {
    let before = usize::try_from(command_id.saturating_sub(1)).unwrap_or(0);
    let others = commands.iter().take(before);
    let count = others.filter(|other| other.r#type == BattleCommand::TYPE_SUBSKILL);
    Skill::TYPE_SUBSKILL + count.count() as i32
}

/// What the actor can choose in games of 2003, with holes: IDs of commands, 0 (once the change
/// of the row) and -1 for no command
fn command_ids(game: &Game, actor_id: i32) -> &[i32] {
    let Some(actor) = game.actors.get(actor_id) else {
        return &[];
    };
    if actor.data.changed_battle_commands {
        return &actor.data.battle_commands;
    }
    let actor = lcf::element(&game.env.db.actors, actor_id);
    actor.map_or(&[], |actor| &actor.battle_commands)
}

/// `GetBattleCommand`: the one at this place of the list with holes
pub fn command_at(game: &Game, actor_id: i32, index: i32) -> Option<&BattleCommand> {
    let ids = command_ids(game, actor_id);
    let id = usize::try_from(index).ok().and_then(|index| ids.get(index));
    lcf::element(&game.env.db.battlecommands.commands, *id?)
}

/// `GetBattleCommands`: without the holes, as the window shows them
pub fn commands(game: &Game, actor_id: Option<i32>) -> Vec<&BattleCommand> {
    let ids = actor_id.map_or(&[][..], |actor_id| command_ids(game, actor_id));
    let ids = ids.iter().filter(|id| !matches!(id, 0 | -1));
    ids.filter_map(|id| {
        let command = lcf::element(&game.env.db.battlecommands.commands, *id);
        if command.is_none() {
            output::warning(format_args!(
                "GetBattleCommands: Invalid battle command ID {id}"
            ));
        }
        command
    })
    .collect()
}

/// `GetEnemyTargetNames`
pub fn enemy_names(game: &Game) -> Vec<String> {
    let enemies = battle::active_battlers(game, Side::Enemies).into_iter();
    enemies
        .map(|enemy| game.battler(enemy).name(&game.env).to_owned())
        .collect()
}

/// The IDs of the actors in the party
pub fn party_actors(game: &Game) -> Vec<i32> {
    game.party.actor_ids().collect()
}

/// `Game_Battle::GetInterpreter().IsRunning()`
pub fn is_event_running(game: &Game) -> bool {
    game.battle.interpreter.interpreter.is_running()
}

/// Whether the message window is there. Then a button is for it.
pub fn is_message_visible(game: &Game) -> bool {
    let window = game.message.window.as_ref();
    window.is_some_and(|message| message.window.visible)
}

/// Somebody whose state wants it attacks one of its friends or its enemies. False if no state
/// does or nobody is there. Takes a random number.
pub fn attack_by_state(game: &mut Game, id: BattlerId) -> bool {
    let side = match game.battler(id).significant_restriction(&game.env) {
        BattlerState::RESTRICTION_ATTACK_ALLY => id.side(),
        BattlerState::RESTRICTION_ATTACK_ENEMY => id.side().other(),
        _ => return false,
    };
    let Some(target) = battle::random_active_battler(game, side) else {
        return false;
    };
    let algorithm = Algorithm::normal(game, id, Target::One(target));
    game.battler_data_mut(id).set_algorithm(algorithm);
    true
}

/// `BattleOptionType::Win`
pub fn kill_all_enemies(game: &mut Game) {
    for enemy in battle::battlers(game, Side::Enemies) {
        let (mut battler, env) = game.battler_mut(enemy);
        battler.kill(env);
        battle::run_state_hooks(game, enemy);
    }
}

/// What the party gets for a victory
pub struct Spoils {
    exp: i32,
    money: i32,
    /// IDs of items
    drops: Vec<i32>,
}

impl Spoils {
    /// Takes random numbers for the items.
    pub fn new(game: &mut Game) -> Self {
        Self {
            exp: battle::exp(game),
            money: battle::money(game),
            drops: battle::generate_drops(game),
        }
    }

    /// What the player reads: the victory, then a line for each thing
    pub fn lines(&self, game: &Game) -> Vec<String> {
        let db = &game.env.db;
        let mut lines = vec![format!("{}{}|", db.terms.victory, game.env.escape_char)];
        if self.exp > 0 {
            lines.push(terms::experience_gained_message(&game.env, self.exp));
        }
        if self.money > 0 {
            lines.push(terms::gold_received_message(&game.env, self.money));
        }
        for item_id in &self.drops {
            let item = lcf::element(&db.items, *item_id);
            lines.push(terms::item_received_message(&game.env, item));
        }
        lines
    }

    /// Those who can still fight learn from it, and the message tells what.
    pub fn take(self, game: &mut Game, message: &mut PendingMessage) {
        for (index, actor_id) in (0..).zip(party_actors(game)) {
            if battler::exists(game, BattlerId::Actor(actor_id)) {
                let old = game.actors.get(actor_id).map_or(0, |actor| actor.exp());
                let exp = old.wrapping_add(runtime_patches::exp_gain(game, index, self.exp));
                actors::change_exp(game, actor_id, exp, Some(message));
            }
        }
        game.party.gain_gold(&game.env, self.money);
        for item_id in self.drops {
            game.party.add_item(&game.env, item_id, 1);
        }
    }
}

/// A message of the battle itself
pub fn message_without_face() -> PendingMessage {
    PendingMessage {
        enable_face: false,
        ..Default::default()
    }
}

/// Whether the item calls its skill when it is used
fn has_skill(item: &Item) -> bool {
    let is_equipment = (Item::TYPE_WEAPON..=Item::TYPE_ACCESSORY).contains(&item.r#type);
    item.r#type == Item::TYPE_SPECIAL || (item.use_skill && is_equipment)
}

/// `CheckEnable` of the window with the items of an actor
fn is_item_enabled(game: &Game, item_id: i32, actor_id: i32) -> bool {
    let Some(item) = lcf::element(&game.env.db.items, item_id) else {
        return false;
    };
    // Also medicine that this actor cannot use
    let is_medicine = item.r#type == Item::TYPE_MEDICINE;
    (is_medicine && (!game.is_battle_running() || !item.occasion_field1))
        || party::is_item_usable(game, item_id, Some(actor_id))
}

/// `EndBattle` for a scene without a [`Base`]
fn end_battle(game: &mut Game, result: BattleResult, on_battle_end: BattleEnd) {
    battle::inc_battle_count(game);
    battle::inc_result_count(game, result);

    if game.start.battle_test.is_some() {
        scene::pop_until(game, SceneKind::Null);
        if let Some(entry) = game.scenes.stack.last_mut() {
            entry.delay_frames = 30;
        }
    } else {
        scene::pop(game);
    }

    match on_battle_end {
        BattleEnd::Nothing => {}
        BattleEnd::Encounter => map::on_encounter_end(game, result),
        BattleEnd::Event {
            branch,
            has_defeat_handler,
        } => commands_scene::on_battle_end(game, branch, has_defeat_handler, result),
    }
}

/// `UpdateScreen`
pub fn update_screen(game: &mut Game) {
    screen::update(game);
    pictures::update(game, true);
}

/// `UpdateBattlers`
pub fn update_battlers(game: &mut Game) {
    for id in battle::all_battlers(game) {
        battler::update_battle(game, id);
    }
    battle::update_animation(game);
}

/// `PrepareBattleAction`: another action if a state or missing SP forbid the one that was
/// chosen. Takes random numbers.
pub fn prepare_battle_action(game: &mut Game, battler: BattlerId) {
    let Some(action) = &game.battler_data(battler).algorithm else {
        return;
    };
    let is_none = action.kind == Kind::None;
    if !game.battler(battler).can_act(&game.env) {
        if !is_none {
            game.battler_data_mut(battler)
                .set_algorithm(Algorithm::none(battler));
        }
        return;
    }
    let side = match game.battler(battler).significant_restriction(&game.env) {
        BattlerState::RESTRICTION_ATTACK_ALLY => battler.side(),
        BattlerState::RESTRICTION_ATTACK_ENEMY => battler.side().other(),
        // No more items, not enough SP, ...
        _ => {
            let action = game.battler_data(battler).algorithm.as_ref();
            if action.is_some_and(|action| !action.action_is_possible(game)) {
                game.battler_data_mut(battler)
                    .set_algorithm(Algorithm::none(battler));
            }
            return;
        }
    };
    // The original crashes when there is nobody
    let algorithm = match battle::random_active_battler(game, side) {
        Some(target) => Algorithm::normal(game, battler, Target::One(target)),
        None => Algorithm::none(battler),
    };
    game.battler_data_mut(battler).set_algorithm(algorithm);
}

/// Tells a battler what has become of its action, which the scene runs. In the original both are
/// the same, so for example the targets that the action has just found are in both. But a state can
/// have put another one in its place.
pub fn update_chosen_action(game: &mut Game, action: &Algorithm) {
    if let Some(chosen) = &mut game.battler_data_mut(action.source).algorithm
        && chosen.kind == action.kind
    {
        chosen.clone_from(action);
    }
}

/// `CallDebug`
fn call_debug(game: &mut Game) -> bool {
    if game.env.debug_flag {
        scene::push(game, SceneRequest::Debug);
    }
    game.env.debug_flag
}

/// `SelectionFlash`
pub fn selection_flash(game: &mut Game, battler: BattlerId) {
    game.battler_data_mut(battler).flash([31; 3], 24, 16);
}

/// `TransitionIn`
pub fn transition_in(game: &mut Game, previous: SceneKind) {
    if previous == SceneKind::Debug {
        scene::default_transition_in(game);
        return;
    }
    let show = (game.system).transition(&game.env, SystemTransition::BeginBattleShow);
    transition::init_show(game, show, None);
}

/// `TransitionOut`
pub fn transition_out(game: &mut Game, next: SceneKind) {
    match next {
        SceneKind::Debug => transition::init_erase(game, Type::CutOut, None),
        SceneKind::Null | SceneKind::Title => scene::default_transition_out(game),
        _ => {
            let erase = (game.system).transition(&game.env, SystemTransition::EndBattleErase);
            transition::init_erase(game, erase, None);
        }
    }
}

/// The window with this number; see `Scene::window`. The message window of a battle is
/// `game.message.window`.
pub fn window(base: &Base, index: usize) -> Option<&Window> {
    Some(match index {
        0 => &base.options_window.window,
        1 => &base.help_window.window,
        2 => &base.item_window.window,
        3 => &base.skill_window.window,
        4 => &base.target_window.window,
        5 => &base.status_window.window,
        6 => &base.command_window.window,
        _ => return None,
    })
}

#[cfg(test)]
pub mod testing;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testing::{database, game_with, map_with};

    #[test]
    fn options_with_unknown_numbers() {
        let mut database = database();
        database.system.easyrpg_battle_options = vec![7, 0, 2, -1, 4];
        database.terms.battle_fight = "Fight".into();
        database.terms.battle_escape = "Run".into();
        let game = game_with(database, map_with(vec![]));
        let (options, window) = Base::create_options(&game);
        let numbers: Vec<_> = options.iter().map(|option| *option as i32).collect();
        assert_eq!(numbers, [-1, 0, 2, -1, 4]);
        // Only those with a text are in the window: Fight, Run and Lose
        assert_eq!(window.list.row_max(), 3);
    }

    #[test]
    fn kinds_of_skills_are_counted_by_the_commands_for_them() {
        let kinds = [
            BattleCommand::TYPE_ATTACK,
            BattleCommand::TYPE_SUBSKILL,
            BattleCommand::TYPE_SKILL,
            BattleCommand::TYPE_SUBSKILL,
            BattleCommand::TYPE_SUBSKILL,
        ];
        let commands = kinds.map(|kind| BattleCommand {
            r#type: kind,
            ..Default::default()
        });
        let first = Skill::TYPE_SUBSKILL;
        for (id, kind) in [
            (2, first),
            (4, first + 1),
            (5, first + 2),
            (0, first),
            (i32::MIN, first),
        ] {
            assert_eq!(subskill_type(&commands, id), kind, "command {id}");
        }
    }

    #[test]
    fn algorithms_of_the_database() {
        let default = AutoBattle::RpgRtImproved;
        assert_eq!(auto_battle_of(-1, default), default);
        assert_eq!(auto_battle_of(0, default), AutoBattle::RpgRtCompat);
        // The original does not survive these
        assert_eq!(auto_battle_of(99, default), default);
        let default = EnemyAi::RpgRtImproved;
        assert_eq!(enemy_ai_of(-1, default), default);
        assert_eq!(enemy_ai_of(0, default), EnemyAi::RpgRtCompat);
        assert_eq!(enemy_ai_of(99, default), default);
    }
}
