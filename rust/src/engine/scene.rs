//! The stack of scenes and what goes on between two frames of one: `src/scene.cpp`.

use super::async_op::{AsyncOp, MapUpdateAsyncContext};
use super::env::Env;
use super::game::Game;
use super::input::Button;
use super::player::TeleportTarget;
use super::scene_actortarget::TargetFor;
use super::scene_battle::BattleArgs;
use super::scene_logo::{self, SceneLogo};
use super::scene_map::{self, SceneMap, TeleportParams};
use super::scene_shop::Offer;
use super::scene_state::{Scene, SceneState};
use super::scene_teleport::TeleportBy;
use super::transition::{self, Type};
use super::view::SceneSprite;
use super::view::list::{self, Id, List};
use super::view::window::Window;
use super::{battle, missing_scene, output, program, scene_battle_2k3, scene_language};

/// `kReturnTitleDelayFrames` and `kStartGameDelayFrames`
const RETURN_TITLE_DELAY: i32 = 20;
const START_GAME_DELAY: i32 = 60;

const IS_BATTLE_PORTED: bool = true;

/// `Scene::SceneType`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SceneKind {
    #[default]
    Null,
    Title,
    Map,
    Menu,
    Item,
    Skill,
    Equip,
    ActorTarget,
    Status,
    File,
    Save,
    Load,
    End,
    Battle,
    Shop,
    Name,
    Gameover,
    Debug,
    Logo,
    Order,
    GameBrowser,
    Teleport,
    Settings,
    Language,
}

impl SceneKind {
    /// The name in traces (`Scene::scene_names`)
    pub fn name(self) -> &'static str {
        match self {
            SceneKind::Null => "Null",
            SceneKind::Title => "Title",
            SceneKind::Map => "Map",
            SceneKind::Menu => "Menu",
            SceneKind::Item => "Item",
            SceneKind::Skill => "Skill",
            SceneKind::Equip => "Equip",
            SceneKind::ActorTarget => "ActorTarget",
            SceneKind::Status => "Status",
            SceneKind::File => "File",
            SceneKind::Save => "Save",
            SceneKind::Load => "Load",
            SceneKind::End => "End",
            SceneKind::Battle => "Battle",
            SceneKind::Shop => "Shop",
            SceneKind::Name => "Name",
            SceneKind::Gameover => "Gameover",
            SceneKind::Debug => "Debug",
            SceneKind::Logo => "Logo",
            SceneKind::Order => "Order",
            SceneKind::GameBrowser => "GameBrowser",
            SceneKind::Teleport => "Teleport",
            SceneKind::Settings => "Settings",
            SceneKind::Language => "Language",
        }
    }

    /// Later stages port the others. [`push`] notes one of them in `report.missing_scene`, and
    /// the program ends after that frame. Battles depend on the game, see
    /// [`SceneRequest::is_ported`].
    pub fn is_ported(self) -> bool {
        !matches!(self, SceneKind::Debug | SceneKind::GameBrowser)
    }
}

/// A scene with what it is told: the constructors of the scenes of the original. Commands ask
/// for one with [`set_requested_scene`], other scenes [`push`] it.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum SceneRequest {
    /// The one at the bottom
    #[default]
    Null,
    Logo,
    Title,
    Language,
    Map {
        /// Number of the saved game that was loaded, 0 for a new game
        from_save_id: i32,
    },
    /// Only `scene_battle::create` makes it: that already changes the game.
    Battle(BattleArgs),
    Menu,
    Item,
    Skill(ActorChoice),
    /// Who gets an item or a skill
    ActorTarget(TargetFor),
    /// Where a skill for teleports or escapes goes
    Teleport(TeleportBy),
    Equip {
        choice: ActorChoice,
        /// The slot under the cursor
        equip_index: i32,
    },
    Status(ActorChoice),
    Order,
    Save,
    Load,
    /// The question before the game ends; the answer yes goes to this scene.
    End(SceneKind),
    Shop(Offer),
    Name {
        actor_id: i32,
        /// Number of the first page of characters
        charset: i32,
        use_default_name: bool,
    },
    Gameover,
    Settings,
    Debug,
}

/// The actors that a scene can show, and the one it begins with
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorChoice {
    pub actor_ids: Vec<i32>,
    /// Place in `actor_ids`
    pub index: usize,
}

impl ActorChoice {
    pub fn of_party(game: &Game, index: usize) -> Self {
        Self {
            actor_ids: game.party.actor_ids().collect(),
            index,
        }
    }

    pub fn actor_id(&self) -> i32 {
        self.actor_ids.get(self.index).copied().unwrap_or(0)
    }
}

impl SceneRequest {
    /// Battles of 2000 are not there yet.
    pub fn is_ported(&self, env: &Env) -> bool {
        match self {
            SceneRequest::Battle(_) => IS_BATTLE_PORTED && !env.has_rpg2k_battle_system(),
            _ => self.kind().is_ported(),
        }
    }

    pub fn kind(&self) -> SceneKind {
        match self {
            SceneRequest::Null => SceneKind::Null,
            SceneRequest::Logo => SceneKind::Logo,
            SceneRequest::Title => SceneKind::Title,
            SceneRequest::Language => SceneKind::Language,
            SceneRequest::Map { .. } => SceneKind::Map,
            SceneRequest::Battle(_) => SceneKind::Battle,
            SceneRequest::Menu => SceneKind::Menu,
            SceneRequest::Item => SceneKind::Item,
            SceneRequest::Skill(_) => SceneKind::Skill,
            SceneRequest::ActorTarget(_) => SceneKind::ActorTarget,
            SceneRequest::Teleport(_) => SceneKind::Teleport,
            SceneRequest::Equip { .. } => SceneKind::Equip,
            SceneRequest::Status(_) => SceneKind::Status,
            SceneRequest::Order => SceneKind::Order,
            SceneRequest::Save => SceneKind::Save,
            SceneRequest::Load => SceneKind::Load,
            SceneRequest::End(_) => SceneKind::End,
            SceneRequest::Shop(_) => SceneKind::Shop,
            SceneRequest::Name { .. } => SceneKind::Name,
            SceneRequest::Gameover => SceneKind::Gameover,
            SceneRequest::Settings => SceneKind::Settings,
            SceneRequest::Debug => SceneKind::Debug,
        }
    }
}

/// What to do when nothing is pending any more (`Scene::async_continuation`). The original
/// keeps functions; these are all that exist.
///
/// The `Option<MapUpdateAsyncContext>` is where the update of the map goes on, `None` from the
/// start.
#[derive(Clone, Debug, PartialEq)]
pub enum Continuation {
    /// After `Start`: first what `Start` itself left, then the transition
    StartDone {
        previous: SceneKind,
        then: Option<Box<Continuation>>,
    },
    MapStart2(Option<MapUpdateAsyncContext>),
    MapUpdateStage1(Option<MapUpdateAsyncContext>),
    MapUpdateStage2,
    MapUpdateSceneCalling,
    MapFinishPendingTeleport(TeleportParams),
    MapFinishPendingTeleport2(Option<MapUpdateAsyncContext>, TeleportParams),
    MapFinishPendingTeleport3(Option<MapUpdateAsyncContext>, TeleportParams),
    /// The quick teleport of `Set vehicle location`; then the target that was reserved before
    /// it is reserved again.
    MapPerformAsyncTeleport(Option<TeleportTarget>),
    /// After the screen went dark for the inn
    MapStartInn,
    /// An actor has come during a battle of 2003.
    BattlePartyChanged,
}

/// One scene of the stack.
#[derive(Default)]
pub struct SceneEntry {
    /// What it draws, while another scene is shown. The scene that is shown has both in `View`.
    pub list: List,
    pub sprites: Vec<SceneSprite>,
    pub kind: SceneKind,
    /// What `start` needs, `None` afterwards
    pub told: Option<SceneRequest>,
    /// From `start` to the end. Not while a function of the scene itself runs. The logo and
    /// the map have none, see [`Scenes`].
    pub state: Option<SceneState>,
    /// Tells a logo from the next logo. The original compares pointers.
    pub number: u32,
    /// Not [`SceneRequest::is_ported`]
    pub is_missing: bool,
    /// `Start` was called.
    pub initialized: bool,
    pub requested_scene: Option<SceneRequest>,
    pub delay_frames: i32,
    pub continuation: Option<Continuation>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PushPopOperation {
    Pushed,
    Popped,
}

/// The stack with the scenes in it. Only the settings can be there twice.
#[derive(Default)]
pub struct Scenes {
    /// The last one is `Scene::instance`.
    pub stack: Vec<SceneEntry>,
    /// Scenes that have left the stack since a scene was last set up. One of them can still be
    /// the one that is shown.
    pub ended: Vec<SceneEntry>,
    pub push_pop_operation: Option<PushPopOperation>,
    /// `static bool init` of `MainFunction`
    pub init: bool,
    /// The scene that was on top when a scene was last set up, `Graphics::current_scene` of the
    /// original. For `start`, `continue_` and `transition_in` it is the previous scene, and
    /// what is drawn belongs to it.
    pub shown: SceneKind,
    /// `SceneEntry::number` of this scene
    pub shown_number: u32,
    /// `SceneEntry::number` of the last one
    last_number: u32,
    /// Logos after the one of EasyRPG; see `GameSetup`
    pub extra_logos: Vec<Vec<u8>>,
    pub logo: SceneLogo,
    /// `restart_title_cache`: a game was started or the language was changed, so everything
    /// begins anew when the title comes back.
    pub restart_title: bool,
    pub map: SceneMap,
}

impl Scenes {
    /// The kind of `Scene::instance`
    pub fn current(&self) -> SceneKind {
        self.stack
            .last()
            .map_or(SceneKind::Null, |entry| entry.kind)
    }

    /// `Scene::Find`
    pub fn contains(&self, kind: SceneKind) -> bool {
        self.stack.iter().any(|entry| entry.kind == kind)
    }

    fn entry_mut(&mut self, kind: SceneKind) -> Option<&mut SceneEntry> {
        self.stack.iter_mut().rfind(|entry| entry.kind == kind)
    }

    /// A scene, also one that has just ended
    fn find(&self, number: u32) -> Option<&SceneEntry> {
        let mut entries = self.stack.iter().chain(&self.ended);
        entries.find(|entry| entry.number == number)
    }

    fn find_mut(&mut self, number: u32) -> Option<&mut SceneEntry> {
        let mut entries = self.stack.iter_mut().chain(&mut self.ended);
        entries.find(|entry| entry.number == number)
    }

    /// The state of the scene that is shown
    pub fn shown_state(&self) -> Option<&SceneState> {
        self.find(self.shown_number)?.state.as_ref()
    }

    /// A window of the scene that is shown, see [`Id::Window`]
    pub fn window(&self, index: usize) -> Option<&Window> {
        self.shown_state()?.window(index)
    }

    /// `TakeRequestedScene` of the scene
    pub fn take_requested_scene(&mut self, kind: SceneKind) -> Option<SceneRequest> {
        self.entry_mut(kind)?.requested_scene.take()
    }

    /// `Scene::instance->GetRequestedScene()`, its kind
    #[inline]
    pub fn requested_scene(&self) -> Option<SceneKind> {
        let request = self.stack.last()?.requested_scene.as_ref();
        request.map(SceneRequest::kind)
    }

    /// `Scene::instance->HasRequestedScene()`
    #[inline]
    pub fn has_requested_scene(&self) -> bool {
        (self.stack.last()).is_some_and(|entry| entry.requested_scene.is_some())
    }
}

/// `Scene::instance->SetRequestedScene`
pub fn set_requested_scene(game: &mut Game, request: SceneRequest) {
    if let Some(entry) = game.scenes.stack.last_mut() {
        entry.requested_scene = Some(request);
    }
}

/// `Push`. `start` of the scene runs in the next frame that is free.
pub fn push(game: &mut Game, request: SceneRequest) {
    let kind = request.kind();
    // The key of the settings works in every scene, which goes on in that frame and can start
    // another scene. And the settings can open the other two, also when they were opened there.
    // They do no harm below each other. In the original only a debug build has this error
    let is_harmless = {
        use SceneKind::{End, Language, Settings};
        matches!(kind, Settings | End | Language)
    };
    if game.scenes.contains(kind) && !is_harmless {
        game.error(format_args!(
            "Multiple scenes of type={} in the Scene instances stack!",
            kind.name()
        ));
        return;
    }
    let is_missing = !request.is_ported(&game.env);
    if is_missing && !game.start.skip_missing_scenes {
        game.report.missing_scene.get_or_insert(kind.name());
    }
    let scenes = &mut game.scenes;
    match request {
        SceneRequest::Logo => scenes.logo = SceneLogo::default(),
        SceneRequest::Title => scenes.restart_title = false,
        SceneRequest::Map { from_save_id } => {
            scenes.map = SceneMap {
                from_save_id,
                ..Default::default()
            }
        }
        _ => {}
    }
    let is_map = kind == SceneKind::Map;
    // Not 0, which is the scene at the bottom
    scenes.last_number += 1;
    scenes.stack.push(SceneEntry {
        kind,
        told: Some(request),
        is_missing,
        number: scenes.last_number,
        delay_frames: if is_map { START_GAME_DELAY } else { 0 },
        ..Default::default()
    });
    scenes.push_pop_operation = Some(PushPopOperation::Pushed);
}

/// `Push(scene, true)`: in the place of the scene on top.
pub fn replace(game: &mut Game, request: SceneRequest) {
    remove_top(game);
    push(game, request);
}

pub fn pop(game: &mut Game) {
    remove_top(game);
    game.scenes.push_pop_operation = Some(PushPopOperation::Popped);
}

pub fn pop_until(game: &mut Game, kind: SceneKind) {
    if !game.scenes.contains(kind) {
        output::warning(format_args!(
            "The requested scene {} was not on the stack",
            kind.name()
        ));
        return;
    }
    while game.scenes.current() != kind {
        remove_top(game);
    }
    game.scenes.push_pop_operation = Some(PushPopOperation::Popped);
}

/// What the scene has is still drawn until the next scene is shown. `list::change_scene`
/// removes it then. A battle that another scene covers is not drawn, so it ends at once.
fn remove_top(game: &mut Game) {
    let scenes = &mut game.scenes;
    let Some(entry) = scenes.stack.pop() else {
        return;
    };
    let is_covered_battle = entry.kind == SceneKind::Battle && entry.number != scenes.shown_number;
    scenes.ended.push(entry);
    if is_covered_battle {
        game.message.leave_battle();
        battle::quit(game);
    }
}

/// `SelectLanguage` for `startup_language`. M6: loads the texts if they are there.
fn warn_of_missing_language(game: &Game) {
    let Some(language) = &game.start.language else {
        return;
    };
    let env = &game.env;
    if !env.has_language_folder {
        output::warning(format_args!(
            "Cannot load translation. 'Language' folder does not exist"
        ));
    } else if !env
        .languages
        .iter()
        .any(|other| other.folder.eq_ignore_ascii_case(language))
    {
        output::warning(format_args!(
            "Translation for '{language}' does not appear to exist"
        ));
    }
}

/// `PushTitleScene(true)`, from the logo.
pub fn replace_with_title(game: &mut Game) {
    warn_of_missing_language(game);
    // The choice of a language on the first start
    if scene_language::is_wanted_at_start(game) {
        replace(game, SceneRequest::Language);
    } else {
        replace(game, SceneRequest::Title);
    }
}

/// `ReturnToTitleScene`. False if the title is there already or was never on the stack.
pub fn return_to_title(game: &mut Game) -> bool {
    if game.scenes.current() == SceneKind::Title {
        return false;
    }
    let Some(entry) = game.scenes.entry_mut(SceneKind::Title) else {
        return false;
    };
    entry.delay_frames = RETURN_TITLE_DELAY;
    pop_until(game, SceneKind::Title);
    true
}

/// `CheckSceneExit`: true if the operation left the scene. Then it does not go on.
pub fn check_scene_exit(game: &mut Game, op: &AsyncOp) -> bool {
    match op {
        AsyncOp::ExitGame if game.scenes.contains(SceneKind::GameBrowser) => {
            pop_until(game, SceneKind::GameBrowser);
        }
        AsyncOp::ExitGame => game.exit_flag = true,
        AsyncOp::ToTitle => {
            return_to_title(game);
        }
        _ => return false,
    }
    true
}

/// `IsAsyncPending`: a transition runs or the scene on top waits some frames.
pub fn is_async_pending(game: &Game) -> bool {
    game.transition.is_active()
        || (game.scenes.stack.last()).is_some_and(|entry| entry.delay_frames > 0)
}

/// `AsyncNext`: goes on with `continuation` at once if nothing is pending, else in the first
/// frame when nothing is.
///
/// `this` is the scene that wants it. It can have left the stack meanwhile (return to the
/// title): then the continuation is lost with it. No continuation runs after an error.
pub fn async_next(game: &mut Game, this: SceneKind, continuation: Continuation) {
    if !is_async_pending(game) {
        run(game, this, continuation);
    } else if let Some(entry) = game.scenes.entry_mut(this) {
        entry.continuation = Some(continuation);
    }
}

fn run(game: &mut Game, this: SceneKind, continuation: Continuation) {
    if game.report.error.is_some() {
        return;
    }
    match continuation {
        Continuation::StartDone { previous, then } => match then {
            Some(then) => {
                run(game, this, *then);
                schedule_transition_in(game, this, previous);
            }
            None => transition_in(game, this, previous),
        },
        Continuation::MapStart2(at) => scene_map::start2(game, at),
        Continuation::MapUpdateStage1(at) => scene_map::update_stage1(game, at),
        Continuation::MapUpdateStage2 => scene_map::update_stage2(game),
        Continuation::MapUpdateSceneCalling => scene_map::update_scene_calling(game),
        Continuation::MapFinishPendingTeleport(tp) => {
            scene_map::finish_pending_teleport(game, tp);
        }
        Continuation::MapFinishPendingTeleport2(at, tp) => {
            scene_map::finish_pending_teleport2(game, at, tp);
        }
        Continuation::MapFinishPendingTeleport3(at, tp) => {
            scene_map::finish_pending_teleport3(game, at, tp);
        }
        Continuation::MapPerformAsyncTeleport(original) => {
            scene_map::perform_async_teleport(game, original);
        }
        Continuation::MapStartInn => scene_map::start_inn(game),
        Continuation::BattlePartyChanged => scene_battle_2k3::place_actors(game),
    }
}

/// `ScheduleTransitionIn`
fn schedule_transition_in(game: &mut Game, this: SceneKind, previous: SceneKind) {
    if !game.transition.is_erased_not_active() {
        return;
    }
    let entry = game.scenes.entry_mut(this);
    let then = entry.and_then(|entry| entry.continuation.take());
    let then = then.map(Box::new);
    async_next(game, this, Continuation::StartDone { previous, then });
}

/// `Start`. Its windows come to the list in the order in which they were made.
fn start(game: &mut Game, number: u32) {
    let Some(entry) = game.scenes.find_mut(number) else {
        return;
    };
    let is_missing = entry.is_missing;
    let Some(told) = entry.told.take() else {
        return;
    };
    let kind = told.kind();
    if let Some(state) = SceneState::start(game, told) {
        for index in (0..).take_while(|index| state.window(*index).is_some()) {
            // The scene can have put one on the list itself, if its place matters
            if !game.view.list.contains(Id::Window(index)) {
                game.view.list.add(Id::Window(index));
            }
        }
        if let Some(entry) = game.scenes.find_mut(number) {
            entry.state = Some(state);
        }
        return;
    }
    match kind {
        SceneKind::Logo => scene_logo::start(game),
        SceneKind::Map => scene_map::start(game),
        // A battle without enemies has ended already
        _ if !is_missing => {}
        _ => missing_scene::start(kind),
    }
}

/// Calls a function of the scene. Its state is out of the game meanwhile.
fn with_state(game: &mut Game, number: u32, act: impl FnOnce(&mut SceneState, &mut Game)) {
    let entry = game.scenes.find_mut(number);
    let Some(mut state) = entry.and_then(|entry| entry.state.take()) else {
        return;
    };
    act(&mut state, game);
    if let Some(entry) = game.scenes.find_mut(number) {
        entry.state = Some(state);
    }
}

fn continue_(game: &mut Game, number: u32, previous: SceneKind) {
    match game.scenes.current() {
        SceneKind::Map => scene_map::continue_(game, previous),
        _ => with_state(game, number, |state, game| state.continue_(game, previous)),
    }
}

/// `Suspend` of the scene that is shown: `next` comes now, or the scene has ended.
pub fn suspend(game: &mut Game, next: SceneKind) {
    let number = game.scenes.shown_number;
    with_state(game, number, |state, game| state.suspend(game, next));
}

/// `Update` of the scene on top, called by `program::update`.
pub fn update(game: &mut Game) {
    let Some(entry) = game.scenes.stack.last() else {
        return;
    };
    let (kind, number) = (entry.kind, entry.number);
    match kind {
        SceneKind::Logo => scene_logo::update(game),
        SceneKind::Map => scene_map::update(game),
        _ if entry.is_missing => missing_scene::update(game, kind),
        _ => {
            if game.input.is_triggered(Button::SettingsMenu)
                && !game.scenes.contains(SceneKind::Settings)
            {
                push(game, SceneRequest::Settings);
            }
            with_state(game, number, SceneState::update);
        }
    }
}

fn transition_in(game: &mut Game, this: SceneKind, previous: SceneKind) {
    let state = game
        .scenes
        .entry_mut(this)
        .map(|entry| (entry.number, entry.state.is_some()));
    match (this, state) {
        (SceneKind::Map, _) => scene_map::transition_in(game, previous),
        (_, Some((number, true))) => {
            with_state(game, number, |state, game| {
                state.transition_in(game, previous)
            });
        }
        _ => default_transition_in(game),
    }
}

/// `next` is the scene on top now. It has not started yet, or it comes back.
fn transition_out(game: &mut Game, this: SceneKind, number: u32, next: SceneKind) {
    let has_state = (game.scenes.find(number)).is_some_and(|entry| entry.state.is_some());
    if this == SceneKind::Map {
        scene_map::transition_out(game, next);
    } else if has_state {
        with_state(game, number, |state, game| state.transition_out(game, next));
    } else {
        default_transition_out(game);
    }
}

/// `Scene::TransitionIn`
pub fn default_transition_in(game: &mut Game) {
    transition::init_show(game, Type::FadeIn, Some(6));
}

/// `Scene::TransitionOut`
pub fn default_transition_out(game: &mut Game) {
    transition::init_erase(game, Type::FadeOut, Some(6));
}

/// `MainFunction`: one step of the scene on top. At most one of these happens to it: waiting,
/// `start` or `continue_`, or an update. A continuation that waited runs before that in the
/// same frame.
pub fn main_function(game: &mut Game) {
    game.scenes.map.teleports_in_frame = 0;
    if is_async_pending(game) {
        program::update(game, false);
        return;
    }
    let Some(entry) = game.scenes.stack.last_mut() else {
        return;
    };
    let (this, number) = (entry.kind, entry.number);
    // The continuation can set another one
    if let Some(continuation) = entry.continuation.take() {
        run(game, this, continuation);
    }

    let is_on_top = |game: &Game| {
        let entry = game.scenes.stack.last();
        entry.is_some_and(|entry| entry.number == number)
    };
    if !is_async_pending(game) && is_on_top(game) && game.report.error.is_none() {
        if !game.scenes.init {
            set_up(game, this, number);
            return;
        }
        program::update(game, true);
    }
    if !is_on_top(game) {
        // The scene could have started a transition itself
        if !game.transition.is_active() {
            let next = game.scenes.current();
            transition_out(game, this, number, next);
        }
        game.scenes.init = false;
    }
}

/// The first frame of a scene after it was pushed or came back.
fn set_up(game: &mut Game, this: SceneKind, number: u32) {
    let previous = list::change_scene(game);
    let entry = game.scenes.find_mut(number);
    let initialized = entry.is_some_and(|entry| std::mem::replace(&mut entry.initialized, true));
    match game.scenes.push_pop_operation {
        Some(PushPopOperation::Popped) if initialized => continue_(game, number, previous),
        Some(_) => start(game, number),
        None => {}
    }
    // Also if the scene has left again at once. The scene below goes on then without
    // `continue_`, and this one stays on the screen, as in the original
    game.scenes.push_pop_operation = None;
    schedule_transition_in(game, this, previous);
    game.scenes.init = true;
}
