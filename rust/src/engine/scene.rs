//! The stack of scenes and what goes on between two frames of one: `src/scene.cpp`.

use super::async_op::{AsyncOp, MapUpdateAsyncContext};
use super::game::Game;
use super::input::Button;
use super::player::TeleportTarget;
use super::scene_language::{self, SceneLanguage};
use super::scene_logo::{self, SceneLogo};
use super::scene_map::{self, SceneMap, TeleportParams};
use super::scene_title::{self, SceneTitle};
use super::transition::{self, Type};
use super::view::list::{self, List};
use super::{missing_scene, output, program};

/// `kReturnTitleDelayFrames` and `kStartGameDelayFrames`
const RETURN_TITLE_DELAY: i32 = 20;
const START_GAME_DELAY: i32 = 60;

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
    /// the program ends after that frame.
    pub fn is_ported(self) -> bool {
        matches!(
            self,
            SceneKind::Null
                | SceneKind::Title
                | SceneKind::Map
                | SceneKind::Logo
                | SceneKind::Language
        )
    }
}

/// A scene that a command wants (`Scene::request_scene`). It starts after the frame.
/// M4 and M5 add what the scene is told, such as the goods of a shop.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneRequest {
    pub kind: SceneKind,
}

impl SceneRequest {
    pub fn new(kind: SceneKind) -> Self {
        Self { kind }
    }
}

/// What to do when nothing is pending any more (`Scene::async_continuation`). The original
/// keeps functions; these are all that exist without menus and battles.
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
}

/// One scene of the stack.
#[derive(Debug, Default)]
pub struct SceneEntry {
    /// What it draws, while another scene is shown
    pub list: List,
    pub kind: SceneKind,
    /// Tells a logo from the next logo. The original compares pointers.
    pub number: u32,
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

/// The stack and the state of the scenes in it. Only the settings can be there twice.
#[derive(Default)]
pub struct Scenes {
    /// The last one is `Scene::instance`.
    pub stack: Vec<SceneEntry>,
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
    pub title: SceneTitle,
    pub language: SceneLanguage,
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

    /// `TakeRequestedScene` of the scene
    pub fn take_requested_scene(&mut self, kind: SceneKind) -> Option<SceneRequest> {
        self.entry_mut(kind)?.requested_scene.take()
    }

    /// `Scene::instance->GetRequestedScene()`, its kind
    #[inline]
    pub fn requested_scene(&self) -> Option<SceneKind> {
        let request = self.stack.last()?.requested_scene.as_ref();
        request.map(|request| request.kind)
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

/// `Push`. The constructor of the scene runs here, `start` in the next frame that is free.
pub fn push(game: &mut Game, kind: SceneKind) {
    // Their key works in every scene, which goes on in that frame and can start another scene.
    // Below that one they do no harm
    if game.scenes.contains(kind) && kind != SceneKind::Settings {
        game.error(format_args!(
            "Multiple scenes of type={} in the Scene instances stack!",
            kind.name()
        ));
        return;
    }
    if !kind.is_ported() && !game.start.skip_missing_scenes {
        game.report.missing_scene.get_or_insert(kind.name());
    }
    let scenes = &mut game.scenes;
    match kind {
        SceneKind::Logo => scenes.logo = SceneLogo::default(),
        SceneKind::Title => scenes.title = SceneTitle::default(),
        SceneKind::Language => scenes.language = SceneLanguage::default(),
        SceneKind::Map => scenes.map = SceneMap::default(),
        _ => {}
    }
    let is_map = kind == SceneKind::Map;
    // Not 0, which is the scene at the bottom
    scenes.last_number += 1;
    scenes.stack.push(SceneEntry {
        kind,
        number: scenes.last_number,
        delay_frames: if is_map { START_GAME_DELAY } else { 0 },
        ..Default::default()
    });
    scenes.push_pop_operation = Some(PushPopOperation::Pushed);
}

/// `Push(scene, true)`: in the place of the scene on top.
pub fn replace(game: &mut Game, kind: SceneKind) {
    remove_top(game);
    push(game, kind);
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
/// removes it then.
fn remove_top(game: &mut Game) {
    game.scenes.stack.pop();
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
        replace(game, SceneKind::Language);
    } else {
        replace(game, SceneKind::Title);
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

fn start(game: &mut Game, kind: SceneKind) {
    match kind {
        SceneKind::Logo => scene_logo::start(game),
        SceneKind::Title => scene_title::start(game),
        SceneKind::Language => scene_language::start(game),
        SceneKind::Map => scene_map::start(game),
        _ => missing_scene::start(kind),
    }
}

fn continue_(game: &mut Game, kind: SceneKind, previous: SceneKind) {
    match kind {
        SceneKind::Title => scene_title::continue_(game, previous),
        SceneKind::Map => scene_map::continue_(game, previous),
        _ => {}
    }
}

/// `Update` of the scene on top, called by `program::update`.
pub fn update(game: &mut Game) {
    match game.scenes.current() {
        SceneKind::Logo => scene_logo::update(game),
        SceneKind::Map => scene_map::update(game),
        kind if !kind.is_ported() => missing_scene::update(game, kind),
        kind => {
            if game.input.is_triggered(Button::SettingsMenu)
                && !game.scenes.contains(SceneKind::Settings)
            {
                push(game, SceneKind::Settings);
            }
            match kind {
                SceneKind::Title => scene_title::update(game),
                SceneKind::Language => scene_language::update(game),
                _ => {}
            }
        }
    }
}

fn transition_in(game: &mut Game, kind: SceneKind, previous: SceneKind) {
    match kind {
        SceneKind::Title => scene_title::transition_in(game, previous),
        SceneKind::Map => scene_map::transition_in(game, previous),
        _ => default_transition_in(game),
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
            set_up(game, this);
            return;
        }
        program::update(game, true);
    }
    if !is_on_top(game) {
        // The scene could have started a transition itself
        if !game.transition.is_active() {
            let next = game.scenes.current();
            match this {
                SceneKind::Map => scene_map::transition_out(game, next),
                _ => default_transition_out(game),
            }
        }
        game.scenes.init = false;
    }
}

/// The first frame of a scene after it was pushed or came back.
fn set_up(game: &mut Game, this: SceneKind) {
    let previous = list::change_scene(game);
    let operation = game.scenes.push_pop_operation.take();
    let entry = game.scenes.entry_mut(this);
    let initialized = entry.is_some_and(|entry| std::mem::replace(&mut entry.initialized, true));
    match operation {
        Some(PushPopOperation::Popped) if initialized => continue_(game, this, previous),
        Some(_) => start(game, this),
        None => {}
    }
    schedule_transition_in(game, this, previous);
    game.scenes.init = true;
}
