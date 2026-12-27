# How the engine is built

For people who know EasyRPG Player and port or change a part of it here. The crate has these
modules:

| module | what |
|---|---|
| `lcf`, `text`, `files`, `gfx` | data files, encodings, folders and archives, pictures; know nothing of a running game |
| `setup` | from a folder and a command line to a `GameSetup`: encoding, engine, patches |
| `engine` | the running game: state, rules and drawing |
| `app` | the program that a player sees: real time, keys, settings, errors on the screen. `android/native/player` puts it into a window (section 12) |
| `probe` | commands of the `headless` program, each the twin of one in `reference/host` |

The port follows the original function by function. A file of `engine` names the file it comes
from in its first line. Functions keep their names in `snake_case`, so `Game_Map::Update` is
`map::update`. What the original does by accident is kept when the state shows it, and gets a
comment.

## 1. One context, no globals

`engine::game::Game` holds what `Main_Data`, `Player`, `Game_Map`, `Input`, `Scene` and
`Transition` are in the original. It is passed as `&mut Game`. The only statics are the log
callback and the queue of warnings for the screen (`output`), and constant tables.

- `game.env` is what a running game reads but does not change: configuration, database, map
  tree, sizes, limits (`constants`), and all questions such as `is_rpg2k3()` and
  `is_patch_maniac()`. It is a field of its own so that it can be borrowed next to others.
- `game.map`, `player`, `party`, `actors`, `system`, `screen`, `pictures`, `message`, ... are
  the game objects. `program::reset_game_objects` replaces them.
- `game.view` is what is on the screen, `game.images` the cache of images (section 11).
- `game.report` is what a run tells the outside: error, coverage.

**Method or function?** What touches only its own object is a method (`Party::item_count`,
`Interpreter::set_index`). What needs more is a free function of the module with the context
first: `party::add_actor(game, id)`. A function that would need a Rust keyword as its name gets
a `_` (`move_`). The version of a base class is called `base_...`.

## 2. Ids instead of pointers

| id | what | how long it is valid |
|---|---|---|
| `CharId::{Player, Vehicle(which), Event(index)}` | `Game_Character*` | one frame |
| `InterpreterId::{Foreground, Event(index), Common(index)}` | `Game_Interpreter*` | one frame |
| `InterpreterKey::{Foreground, Event(id), Common(id)}` | the same with event IDs | always; ask `game.find_interpreter(key)` |
| `i32` | actors, pictures, items, ... as in the data files | always |

`map.events` changes its length only between frames (a new map, or the async operations that
clone and destroy events). Everything that outlives a frame, such as a choice that waits for the
player, keeps an event ID.

A virtual function is a `match` on the id (`character::update_next_movement_action`). There are
no traits for game objects. `BattlerId::{Actor(id), Enemy(index)}` works the same way: actors
stay in `game.actors`, enemies get a list of their own, and what both share takes the id.

## 3. Borrowing: the patterns

1. **Look up again.** Take the id, not a reference, over a call with `game`.
   ```rust
   let character = game.character(ID);
   if character.is_stopping() { return false; }
   base_move(game, ID, direction);
   let character = game.character(ID);          // again after the call
   ```
   This is not only for the compiler: `character::move_` can run the update of *another* event
   (`make_way`), and that can change this one.
2. **Different fields at once.** `event::refresh_page`:
   `let Game { rand, map, .. } = game;` then use both. Or pass one field to a method of another:
   `actor.change_hp(&game.env, -damage, false)`.
3. **Hold a database entry while the game changes.** `player::move_`:
   `let db = game.env.db.clone();` clones an `Rc`, not the data. At run time the database changes
   only for a setting of battles, with `Rc::make_mut`, and as a whole for another language, with
   `Env::set_database`.
4. **Interpreters stay where they are.** `interpreter::step` clones the `CommandList` of the
   frame, an `Rc`, and calls the command with `game` and the `InterpreterId`:
   ```rust
   let commands = frame.commands.clone();
   execute_command(game, id, &commands[command])
   ```
   So a command can refresh the map, end its own event or change the page it runs on. Never take
   an interpreter out of its owner (`mem::take`): others would see an event that does not run.
5. **Build first, then hand over.** A `PendingMessage` is a local value of the command; functions
   that add lines get `&mut PendingMessage` next to `&mut Game`.
6. **Collect ids, then change** when a loop calls something with `game`:
   `for index in 0..game.map.events.len()`, `let ids: Vec<i32> = game.party.actor_ids().collect()`.
   Only for short lists, never for command lists or data.

Speed: nothing in the update of a map allocates for every event or command. No `String`, `Vec`
or move route is cloned per frame. Command lists are `Rc`s; the events of the map have empty
`event_commands` because the commands are in `Page::commands`, and `env.common_commands(id)` has
those of common events.

## 4. State: saved and hidden

An object keeps the `lcf` structure of the save file as its field `data` and hidden values next
to it (`Player { data: SavePartyLocation, last_encounter_idx, .. }`). Do not make a second copy of
a value that `data` has. Characters share `SaveMapEventBase`; the simple questions and changes of
`Game_Character` are its methods.

The state that is compared is `save::fill_save`, the same as `FillAll` in
`reference/host/play.cpp`. Where an object keeps a value in another form it has a `save_data`
that brings it back (`Interpreter::save_state`, `Event::save_data`).

`save::save` writes this state, with a title for the list of files, through `game.files.save`: a
`SaveFolder` over the trait `files::Storage`, which writes a whole file or leaves the old one.
`load::load_savegame` reads it. Each object has a `set_save_data` or `setup_from_save` that takes
its chunk and makes the hidden values new. A saved game is data of a game like any other: the
map, the database or the file itself can have changed since it was written.

## 5. A frame

`program::main_loop` → `scene::main_function` → `program::update` (`Player::Update`):

1. if the scene on top waited for something that is done now: its `Continuation`. This is
   before the update, in the same frame;
2. if the scene is new or came back: `start` or `continue_`, and the frame has no update at all.
   The next steps are for the other frames;
3. exit or reset, frame counter `+1`, `input::update`, transition or delay frames;
4. if nothing is pending: the scene's `update`. For the map that is `map::update`:
   refresh → common events → map events → player → vehicles → message window → timers → screen →
   pictures → foreground events → panorama;
5. if the scene has left the stack: its way out, usually a transition;
6. the drawing point: `message_overlay::update`, then `view::draw` (section 11). The original
   takes random numbers there, once for fog and sand: `weather::prepare`. That is the only state
   that drawing changes.

While a transition or a wait for the scene is pending, only step 3 runs and the counter stands
still. The trace is written after `main_loop`.

**Random numbers** decide everything after them. There is one generator, `game.rand`. Keep every
call, its order and its range, also `number(a, a)` and calls whose result is not used. Move
nothing out of a condition or into one.

**Async operations.** A command that needs the scene puts an `AsyncOp` into its interpreter and
returns `true`; the loop then stops. The owner hands it up, and `map::update` returns with
`suspended = Some(MapUpdateAsyncContext { op, at })`, where `at` is the ID of the event. The scene
does it (perhaps over many frames) and calls `map::update` again with the same value, which goes
on behind that place. What waits meanwhile in the scene is one of the closed set
`scene::Continuation`; the original keeps functions there. Add a variant, never a closure.
A continuation belongs to a scene, not to the top of the stack: `scene::async_next(game, this,
continuation)` drops it if that scene is gone. After `game.error` none runs any more; without
that rule a teleport that fails would start itself again for ever.

The inn and the quick teleport need two waits. What comes after both is kept in
`scenes.map` (`then` of `scene_map::on_async_suspend`). The quick teleport is what `Set vehicle
location` does with the player on board, without any patch; a usual teleport that was reserved
before it comes back afterwards.

**Scenes.** Section 13.

**Messages.** The window lives in `game.message.window` and is updated by step 2 above.
Interpreters only ask `message::can_show_message` and `is_message_active`, and hand over a
`PendingMessage`. A choice carries a `ChoiceContinuation` (an `InterpreterKey` and what to do),
and `commands_message::continue_after_choice` runs it. The window decides frame by frame how long
a text takes, so its rules for waiting are state although they look like drawing.

## 6. Event commands

`interpreter/dispatch.rs` maps a code to a function and its least number of parameters. All
commands are there already.

```rust
pub fn command_erase_event(game: &mut Game, id: InterpreterId, com: &Command) -> bool
```

- `com.param(i)` is 0 for parameters that are missing. `com.string` is the text.
- `true`: go on with the next command in this frame. The index goes one on, unless the command
  changed it.
- `false`: stop for this frame. The index stays, so the same command runs again. A command that
  is done but wants to stop increases the index itself.

After a change of switches or variables call `map.set_need_refresh...` as the original does.

## 7. Errors

- Data of a game never causes a panic. Indexes from data go through `lcf::element`, `get`,
  `get_mut`; sums and products of game values use `wrapping_` or `saturating_` functions where
  the original can overflow. A panic is a bug.
- `Output::Warning` and `Debug` are `output::warning` and `output::debug`.
- `Output::Error` ends the original at once. Here `game.error(format_args!(...))` keeps the text;
  return as soon as possible. Interpreters stop, continuations do not run, and `main_loop` answers
  `Frame::Error`. The trace gets the line `ERROR <text>` in the place of the line of that frame,
  and nothing after it, not even `END`.
- Before a game runs, functions return `Result<_, String>` with that text (`setup`).

## 8. What there is not

Projects of the EasyRPG editor (XML) are refused with a message (`setup`), and the list of games is
that of the app and no scene of the engine (`SceneKind::GameBrowser` is never on the stack).
`--record-input` is accepted but records nothing, automatic screenshots exist only in the app and not in
`headless`, and the title that a language gives the game is not shown: the app has no window title.

## 9. Comparing with the original

Three ways, from small to large:

1. **Unit tests with a small game**: `engine/testing.rs`, like `tests/mock_game.cpp`.
   `testing::game(events)` makes a map in memory, `update_map` runs a frame of it without a
   scene. A command that needs the scene stops the test. The unit tests of the original
   (`tests/*.cpp`) can be translated with it.
2. **A small game here and in the original**: `testing::compare_with_original(&Case { .. })`. It
   writes maps, database, map tree and keys as files, plays them from the logo to the last key
   with all scenes, and compares every line of the trace, up to the end or the error. On a
   difference it prints the values.
   ```
   EASYRPG_REFERENCE=<build>/player/headless cargo test --lib engine
   ```
   Without the variable the tests only play here, so look twice whether it was set. Write one
   case for each command and each branch; `engine/tests` has examples for events, scenes and
   messages. Break a rule once to see that the case notices it: a wait that ends with a button
   hides a wrong duration.

   `testing::save_and_go_on(&case, &moments)` saves the game at some frames in both programs,
   compares the files byte by byte and goes on with them. Whoever adds a hidden value to an object
   thinks of what it is after loading, and adds a moment to a case.

   To compare only a part of the state, name its chunks (`Case::chunks`):

   | chunk | what |
   |---|---|
   | 65, 66, 67 | system, screen, pictures |
   | 68, 69–6b | player, vehicles |
   | 6c, 6d, 6e | actors, party with its items, targets |
   | 6f | map and its events, with their parallel interpreters |
   | 70 | panorama |
   | 71, 72 | foreground interpreter, common events |

   Events that wait, choose or call show themselves in 6f, 71 and 72, not in 65.

   With `Case::pixels: Some(n)` it also compares the picture of every frame, from the frame
   counter `n` on. The first frame that differs is printed with the rectangle and the number of
   pixels; `EASYRPG_KEEP_PICTURES=<folder>` keeps both pictures there, and with
   `EASYRPG_KEEP_EVERY=10` also every tenth picture, to see what a case plays. `testing::Image` makes
   small PNG, BMP and XYZ files for `Case::files`.
3. **Whole games**: `headless play --trace` here and in `reference/host`, with the scenarios of
   `reference/scenarios.py` (set `maps`), the random games of `reference/random_maps.py` and
   those with images of `reference/draw_maps.py`. They stop before the first menu or battle, and
   all lines are equal up to there, with the state and with the pictures (`--layers
   state,pixels`). `reference/pixel_diff.py` shows where pictures differ. The README next to this
   file has the commands. `--save-frame N` of both programs writes a saved game after frame `N`
   without a menu, and `--load-game-id` goes on with one. `reference/scenario_ends.json` holds
   where these walks end, see `scenarios.py --help`.

For things that are not in the state (encoding, `RPG_RT.exe`, widths of characters) add a command
to `reference/host` and its twin to `probe`.

## 10. Working on several parts at once

- Agree on one owner for each file. Shared files (`game.rs`, `env.rs`, `engine/mod.rs`,
  `testing.rs`, `async_op.rs`, `interpreter/dispatch.rs`, `rand.rs`) get additions only.
- Tests belong to the part they check: unit tests next to the code, comparisons in a file of
  `engine/tests/`.
- Before handing over: `cargo fmt`, `cargo clippy --all-targets` without warnings, `cargo test`
  with and without `EASYRPG_REFERENCE`, and all walks of the three sets without a difference.

## 11. Drawing

`engine::view` has one file for each thing that is drawn. It does not know the window of the
system: the program asks `game.view.screen()` for the finished `Bitmap` after each frame. Before
that it draws its counter of pictures on it (`app/fps_overlay.rs`), as in the original, because the
next transition begins with this picture.

**Two moments.** As in the original, a thing takes over a part of the state when the scene
updates it, and reads the rest when it is drawn. Which part is which decides pixels (a character
changes its image in `update`, its position in `draw`), so look at both functions there.

| when | what |
|---|---|
| `scene_map::start` | `spriteset_map::create`, the message windows, weather and battle animation (`screen::init_graphics`), pictures (`pictures::init_graphics`) |
| after each `map::update`, also one that a command has stopped, and in the first frame of a transition | `spriteset_map::update` |
| another map, a quick teleport | `spriteset_map::refresh`: new tiles and characters |
| at once by the command | chipset, panorama, replaced tiles, system graphic: `spriteset_map::*_updated`, `on_substitute`; pictures, battle animations |
| `map::update`, `scene_*::update` | the windows |
| end of `main_loop` | `message_overlay::update`, `view::draw` |

`view::draw` takes the `View` out of the game for its time. So a thing gets `&Game` and may change
itself, but nobody finds `game.view` inside of `draw`. Windows are the exception: they live with
the state of their scene (`message.window`, `SceneMenu::command`), so their `draw` has `&self`,
and they get what they need in `update`.

**The list.** `view.list` has `(z, Id)`; `View::place` tells the `z` and `View::draw` draws what an
`Id` stands for. It is sorted before each drawing, and equal `z` stay in the order in which they
came. So the order of `list.add` is the order of the constructors in the original; keep it. A thing
that is replaced by a new one goes to the end (`add`). What is gone (`place` is `None`) leaves by
itself. Each scene has its own list. `Id::is_global` goes on in every next scene, `is_shared` in
the next map or battle.

**Transitions.** While one runs, only it and what is above it is drawn, on the picture of the
frame before. `transition::update` has made the pictures before and after it in its first frame:
`view.transition.screen1` and `screen2`, with `view::draw_scene`, which draws everything below it.
A screen that was erased stays black, and only what is above the transition is drawn.

**Images.** `view::cache` has a function for each folder: `cache::charset(game, name)`. It always
returns an image; what is missing or damaged is replaced as in the original, with its warning.
Warnings and infos are on the screen (`MessageOverlay`), so their text and frame matter, and also
how often something is loaded: an image that nobody has is forgotten after some seconds, and the
warning comes again. Keep an `Rc<Bitmap>` where the original keeps a `BitmapRef`. `sprite_effect`
keeps images with tone, flash and turned around; `Sprite` does all of that by itself.
`game.exit_flag`: a program that ends loads nothing any more.

**Texts.** `engine::text_draw` draws and measures them with a `Font` of `engine::font`:
`Font::current(&game.env, &game.system.data)` is the one that the game has chosen. It takes the
system graphic for its colors, or one plain color. A game can have fonts of its own, see section 17.

**Adding a thing**

1. Its file in `view/` with the struct, `new`, `update` if it has one, and `draw`. If it is an
   image with a position, it has a `Sprite`.
2. A place for it: a field of `View` or of the state of its scene. `list::change_scene` drops
   both.
3. An `Id`, with its lines in `View::place` and `View::draw`, and `is_shared` if needed.
4. `list.add` where the original makes it.
5. A case with `pixels`.

`view/frame.rs` with `engine/tests/drawing.rs` is the smallest example.

**Rules.** `draw` allocates nothing and copies whole rows; what costs time is made when something
changes. It takes no random numbers. An image or a number of the game never causes a panic: clip
with `Rect`, and calculate with `wrapping_` functions where the numbers come from data.

## 12. The app

`app::App` is the program without its window: it knows neither SDL nor Android. The platform
fills `app.devices` (keys that are down, sticks, fingers), calls `app.next_picture(now)` for each
picture of the display and shows `app.picture()`. Time is a `Duration` that the platform passes,
so tests play minutes in no time (`app/tests.rs`).

- **Files.** The platform adds its foreign file systems to `app.storages` (`files::Storage`: folders
  behind addresses such as `content://`). `files::Folders::open` asks them for each path they know, so
  the engine sees one kind of folder (`files::View`). A list is asked for once and kept, because each
  question can cost milliseconds. `app.open_asset` opens a file inside the program (`apk://`).
- **Time.** `app::clock` decides how many frames a picture gets, with 60 in a second: none, one or
  more. `program::next_frame` plays one, and `view::draw` draws once after the last of them. The
  `headless` program uses `program::main_loop`, which draws every frame; the order of the calls is
  the same, but weather takes its random numbers when it is drawn, as in the original.
- **Keys.** `app::keys` has the keys of each button. Their buttons go to `game.input.held`, and
  `input::update` makes the rest of them (pressed, triggered, repeated, directions), also for a
  replay, which has its own `game.input.source`.
- **Errors.** `Output::Error` and a panic both end in `App::fail`: a text over the last picture until
  a key is pressed. Nothing of the game runs any more then.

## 13. Scenes

`scene.rs` has the stack and what goes on between two frames; the trait `Scene` in
`scene_state.rs` says what a scene can do; each scene is a struct in its file, with its windows
as fields. `SceneState` is an `enum` of all of them, the macro there writes the `match`. The logo
and the map are older and have their state in `Scenes`. Small examples: `scene_end.rs`, then
`scene_menu.rs`.

**What a scene is told** is a variant of `SceneRequest`, the arguments of the constructor in the
original: `SceneRequest::Skill(ActorChoice::of_party(game, 0))`. Three ways to it:

- a command: `scene::set_requested_scene(game, request)`; the map pushes it after its update;
- another scene: `scene::push(game, request)`, or `scene::replace` for `Push(.., true)`;
- `scene::pop`, `pop_until(game, kind)`, `return_to_title` go back.

All of them only change the stack, the rest of the function still runs. So `return` after them
where the original does.

**The life of a scene**

| when | what |
|---|---|
| `push` | the request waits in the `SceneEntry`, no window exists yet |
| its first frame | `SceneX::start(game, ..)` makes it with its windows |
| each frame, but not in transitions | `update(game)` |
| another scene comes on top or it has ended | `suspend(game, next)`, before the first frame of the next scene is drawn |
| the scenes above it are gone | `continue_(game, previous)` instead of `start` |
| it has left the stack | it stays in `scenes.ended`, because its windows are drawn until the next scene is shown; `list::change_scene` drops it |

`transition_in` and `transition_out` have the usual fades of 6 frames unless a scene has its own.
While a function of a scene runs, its state is out of `game`: use `self`, not `game.scenes`.
The background is black, or the picture of the title for title, settings and languages
(`view::title`). A picture or another image that is no window goes to `view.sprites` and gets
`Id::Sprite(number)` in the list.

**Windows.** `Scene::window(index)` lists all windows of the scene, also those that are not
visible, **in the order of the constructors in the original**: windows have equal `z`, so this is
the order in which they are drawn. A window that is made later (a list of the settings, for
example) gets the next number and `view.list.add(Id::Window(number))`; it is drawn while `window`
returns it.

A window is a struct with `pub window: Window`, `new` (constructor and first `refresh`), `refresh`
and, if the original has one, `update`. `Window` has place, size, frame, cursor, contents and its
animations: `draw_text`, `draw_text_in` (aligned in a rectangle), `start_movement`, `margins`.
`view/window_base.rs` has all that draws something of the game: faces, HP, states, money, names of
parameters, `item_color`. A window shows the system graphic of its last `update`. Some scenes do
not update all of their windows; keep that.

**Lists.** `Selectable` is the cursor of a window: `index` (-1 for none), columns, scrolling, keys.
The window keeps the rows, so both are passed: `list.set_index(&mut window, 0)`,
`list.item_rect(&window, index)`. In `update` call `list.update_window(&mut window, game)`, it
also updates the window and plays the sound of the cursor. `Cursor::Large` is for faces. Make the
contents with `list.create_contents` after `item_max` is known. Which entries are disabled is a
matter of the window: it draws them with `item_color(false)`, and the scene plays the buzzer.

**Help texts.** The original lets a list call `UpdateHelp` on another window. Here the list
remembers that and for which entry: after everything that moves the cursor, also `set_index`, call
`if let Some(index) = list.take_help()` and set the text of the `WindowHelp`. While a list scrolls
the text is old, and `None` leaves it so; do not use `index` instead. `SetHelpWindow` is
`list.request_help(&window)`.

**Results for events.** An event that waits for a scene has two ways:

- something that goes on in the scene of the map in a later frame, such as a message or a
  teleport, is a variant of `scene::Continuation`;
- a branch that the scene chooses itself (transaction of a shop) is a `BranchTarget`, made by the
  command and told to the scene, which calls `target.choose(game, branch)`. This has to happen in
  `suspend`, before the map goes on, so it can be no continuation of the map.

Everything else, such as a new name, is written into the game at once by the scene.

**The debug menu** (`scene_debug.rs`) is one scene with a stack of views of its own; its modules
say what the two windows list (`range`), what a choice does (`actions`) and how running events
are read (`states`). What has to outlive it, the cursor positions, is `game.debug_positions`,
which a new map scene clears. It shows values as they are, so what only it needs of another part
(a JSON string that was read, the data of a string picture) is a small reading function there.

**To add or to fill in a scene**

1. Its file with the struct, `start` and `impl Scene`; its windows in `view/window_*.rs`.
2. A new one: a variant of `SceneRequest` with what it is told and its line in `kind()`, a line in
   `scene_state!` and one in `SceneState::start`.
3. Rules, such as using an item, go to `party.rs` and `actors.rs`, not into the scene.
4. Cases with pixels: `engine/tests/scene_menu.rs` has a database with names and images for
   everything that menus show (`menu_database`, `menu_case`) and `presses` for a list of keys.
   Compare 2000, 2003 and English 2003 (`ENGINES`), and a larger screen once.

## 14. Sound

`sound/` turns files into samples and knows nothing of games. `engine::audio::Audio` is what
`Audio()` is in the original, and the rules (which music, when it stops, what is remembered) are in
`engine::system`: everything that wants a sound calls `bgm_play`, `bgm_fade`, `se_play` and so on.

```text
Stream -> Source (wav, vorbis, opus, mp3, module) -> Decoder -> Resampler -> Mixer -> Speaker::play
       -> midi::Player (sequencer, synth)            volume,    rate and     33 channels, one sum
                                                     loop       pitch        with a limit
```

- All samples are `i16`, as everything of the original is that Android uses. Music has two
  channels, so that a new piece does not wait until the old one is gone, and sounds have 31.
- **Two threads.** `Speaker` is shared by the game and by the thread of the system that asks for
  samples. Hold `speaker.mixer()` only for short changes: opening a file, decoding a whole sound and
  the tables of a resampler come before it (`Sounding::music`, `Sounding::sound`), or the sound
  stutters. If `Speaker::play` panics, all sounds end and the game goes on.
- Without a speaker (`--no-audio`, and in `headless` without `--audio`) `Audio` is `EmptyAudio` of
  the original: music never plays, but counts as played once after 5 seconds.
- `Kind` is the type of a file, found in its first bytes and never in its name.
- MIDI files are played with a soundfont, if the settings or the game have one, or else with GUS
  patches, if there is a `wildmidi.cfg`, or else with the built-in FM synthesizer. The soundfont is
  read once for each game, the patches for each song.
- `module/` plays tracker music (MOD, XM, S3M, IT) with the same samples as libxmp-lite.
- **Comparing.** `headless sound SCRIPT` runs a list of sound commands without a game (`open FILE` and
  `read` decode one file). `play --audio --layers sound` adds the hash of all that is heard in a frame
  to its line, and `Case { sound: true, .. }` does that in a test.
  `play` asks for the samples of each frame after it, so both programs change sounds at the same
  sample. In the app the system asks when it wants to. `reference/compare_sound.sh` compares lists
  of sound commands (`reference/sound_cases.py` writes them) without a game.
- **What does not sound the same as in the original.** Everything else has the same samples on x86.
  - Vorbis and MP3 are at most 1 of 32768 away, Opus at most 9: other code computes them, and their
    last digits are rounded elsewhere. The sum of many sounds can be a little further away.
  - Every song gets a new soundfont synthesizer. The original goes on with the old one, so from the
    second song on its noise (2 of 32768) and the start of its blocks (1.5 ms) are others.
  - A second MIDI file next to the first one is heard. In the original it is silent with a
    soundfont.
  - MIDI in a file for a sound, which has to be named as a WAV file for that, is played at its
    speed. The original decodes it at a hundredth of the speed, which takes minutes. A `.link` file
    of the KeyPatch can name a MIDI file too.
  - A MIDI file that is cut off plays what is there. The original can hang.
  - An MP3 file whose channels change on the way goes on as it should. The original plays the rest at
    half or double speed. The frames of damaged MP3 files can sound differently.
  - MP3 files of 24 kHz and less with intensity stereo, which LAME does not write, have another right
    channel in some bands (crate `nanomp3-core`).
  - The FM synthesizer keeps at most 128 notes in a channel. The original has no limit and gets
    slower and slower if a song never lifts the pedal.
  - A sound effect ends after 25 minutes with two channels. The original decodes all of it before it
    plays, and a tracker module of 2 KB can go on until the memory is full.
  - GUS patches and tracker modules sound the same, except for damaged ones: where the libraries read
    behind the end of a sample, there is silence here. Soundfonts and OPL3 inside of `wildmidi.cfg`
    are not supported.
  - A chosen soundfont is also found if its line in `config.ini` is longer than 199 bytes, as many
    addresses on Android are. The original cuts the line there.

## 15. Battles

| file | original | what |
|---|---|---|
| `battler.rs` | `game_battler.cpp`, parts of `game_actor.cpp` | what actors and enemies have in common |
| `enemy.rs` | `game_enemy.cpp` | |
| `algo.rs` | `algo.cpp`, `attribute.cpp` | formulas for hits and damage |
| `algorithm/` | `game_battlealgorithm.cpp` | an action, step by step |
| `battle.rs` | `game_battle.cpp`, `game_enemyparty.cpp`, `game_party_base.cpp` | the battle that goes on, both parties |
| `enemy_ai.rs`, `auto_battle.rs` | `enemyai.cpp`, `autobattle.cpp` | who does what if nobody chooses |
| `interpreter/battle.rs`, `commands_battle.rs` | `game_interpreter_battle.cpp` | events of battles |
| `scene_battle.rs` | `scene_battle.cpp` | what both scenes share, also what the original has twice; `testing.rs` is for the tests of both |
| `scene_battle_2k3/`, `scene_battle_2k/` | `scene_battle_rpg2k3.cpp`, `scene_battle_rpg2k.cpp` | the scenes of 2003 and 2000: `mod.rs` the frame, `actions.rs` what the player chooses, `ui.rs` the windows, `action` the steps of an action |
| `view/spriteset_battle.rs`, `background.rs`, `sprite_actor.rs`, `sprite_enemy.rs`, `sprite_weapon.rs` | the same names | the pictures |
| `view/window_battlestatus.rs`, `window_battlemessage.rs` | the same names | the second one is for 2000 only |
| `terms.rs` | `game_message_terms.cpp` | the sentences of battles of 2000 |

**The life of a battle.** A command or a step fills `BattleArgs`. `scene_battle::create` is the
constructor of the scene: music, sound and terms change at once. When the scene starts, it calls
`battle::init`, and `env.is_battle_running` is true from then on until the scene is gone and
`view` calls `battle::quit`, which is a frame after the scene has left the stack. `BattleEnd` tells
what happens to the event or the map then: the original keeps a function.

**Battlers.** `Battler` is somebody to ask, `BattlerMut` somebody to change, `BattlerData` what only
battles need. Their methods get `&Env`, which knows whether there is a battle. Three ways:

```rust
game.battler(id).hp()                          // one question
let (mut target, env) = game.battler_mut(id);  // one change
target.change_hp(env, -5, true);
let Game { actors, battle, env, rand, .. } = game;  // two of them, or random numbers besides
let source = Battler::of(actors, battle, source);
```

What needs more than the battler itself, such as its party or its picture, is a free function with
`game`. An enemy keeps its index for the whole battle; an actor may leave the party.

**Actions.** The action that a battler has chosen stays in `BattlerData::algorithm`. The scene works
on a copy, takes it out of itself for each step and passes `&mut Algorithm` and `&mut Game`.
Everything that others can ask about a chosen action (kind, skill, original targets) does not
change while it runs.

**The scene's state is out of the game** while it runs, as for all scenes. What events and rules do
to the picture therefore are free functions of `view/sprite_actor.rs`, `spriteset_battle.rs` and
`scene_battle_2k3::{on_party_changed, on_event_hp_changed}`, with the data in `game.view.battle`.
They do nothing without a sprite: battles of 2000 have none for actors.

**The message window** of a battle is another one than that of the map: `message.enter_battle`,
`leave_battle`. It stays when a map is gone or was never there, as in a battle test: `leave_map`.

**Comparing.** In a battle each line of the trace also has every battler; `TraceBattler` in
`reference/host/play.cpp` explains the values.

**Where the original crashes** or reads memory that is not there, the port goes on. The random
games of `reference/battle_games.py` leave these cases out, so they are not compared:

| case | here |
|---|---|
| battle of 2003 without an actor who lives or is there, an actor who leaves while somebody aims at them | the action has no target and ends |
| an event takes the action of a battler who is about to begin | the action ends |
| attack with two weapons of which only one goes to the target | the actor stays where the first one ends |
| ranged weapon for a single target, but the action is for a whole party | no weapon flies |
| a state that makes immune to states with a higher number | all are removed |
| a name of a background that becomes empty | nothing is drawn behind the battle |
| a pose with a battle animation that does not exist | the same warning, no animation |
| an unknown battle option before "Escape", unknown numbers of algorithms | the option does nothing, the usual algorithm |
| maximum of HP or SP 0 in a condition, agility 0 of everybody | 0 percent, 0 |

## 16. Patches

A patch is a change that makers of games made to `RPG_RT.exe`. `setup` finds out which ones a game
has, `env` answers (`is_patch_maniac()`, `is_patch_dynrpg()`, ...), and an event can switch some of
them on or off for itself (`copy_active_flags`). A command of a patch that is off does nothing.

| file | original | what |
|---|---|---|
| `maniac_patch.rs`, `maniac_pixels.rs`, `global_save.rs` | `maniac_patch.cpp` | expressions, arrays, keys; pixels of pictures; `Save.lgs` |
| `strings.rs`, `json.rs`, `regex.rs` | `game_strings.cpp`, `json_helper.cpp`, and what these use of nlohmann::json and `std::wregex` | string variables |
| `windows.rs` | `game_windows.cpp` | pictures with texts |
| `dynrpg/` | `game_dynrpg.cpp`, `dynrpg_*.cpp` | the plugins that EasyRPG has built in; comments call them |
| `ineluki.rs` | `game_ineluki.cpp` | KeyPatch: scripts with the names of sounds |
| `destiny.rs` | `game_destiny.cpp` | only reads its scripts, as the original |
| `runtime_patches.rs` | `game_runtime_patches.cpp` | PowerMode 2003, MonSca, EXPlus, GuardRevamp and other small ones |
| `interpreter/commands_maniac*.rs`, `commands_strings.rs`, `commands_easyrpg.rs` | `game_interpreter*.cpp` | their commands |

- **Which command runs.** `interpreter::resolve_command` comes before every command: `Call command`
  of the Maniac patch builds another command out of variables, and the plugin `DynParams` changes
  the next one. Commands that read the ones behind them (messages, choices, comments) have to ask
  it, too.
- **Who hears of a changed variable.** Commands change variables through `interpreter::set_variable`
  or tell `on_variable_changed` afterwards, which leads to `runtime_patches`. The clock of DynRPG
  also reads and changes them, by a hook in `Variables`.
- **Plugins.** `dynrpg::with_plugins` takes the plugins out of the game while one of them runs.
  They change switches and variables with `dynrpg::set_switch` and `set_variable`.
- **Texts are UTF-8** and lengths are numbers of characters. Bytes of a file that are none get
  lost. In the original they stay, so such a string has another hash and another saved game.
- **Files.** An event reads files of the folder of the game and of its saved games, and writes only into
  the second one (`SaveFolder::view_to_write`). No name leads out of them (`path::leaves`), and no
  link in the folder of the saved games is followed when something is written.
- **Limits.** A game can ask for a string of a gigabyte or a loop without an end. Where the original
  runs out of memory or never answers, the port has a limit: it stops the operation, mostly with a
  warning. Each limit is a constant with a comment, for example `strings::MAX_LENGTH`.

**Different on purpose**, besides the limits:

| case | here |
|---|---|
| numbers with a fraction that do not fit into a variable | the lowest number, as on a PC. The original on a phone takes the nearest one |
| a file that an event has just written into a new folder | is found at once. The original finds it after a restart |
| pictures, texts and `.dyn` files that end too early or say something impossible | what is there is used |
| the DynRPG clock | counts from its first use, not from the start of the device. Nobody sees that but a game that shows the start of the session itself |
| times inside the engine (images that nobody uses, the music of an inn) | count frames. The original counts seconds, which is another time if an event has changed the speed of the game |
| the mouse commands of KeyPatch | do nothing in the app, which has no mouse buttons |
| names of pictures, sounds and scripts with `..` | reach everything in the folder of the game, but nothing outside of it |
| a letter that is not ASCII behind a `\` that belongs to no command | stays whole. The original can lose a part of it, and with it the end of the line |
| a command that needs a text file, another map or the size of a picture in the frame in which the player leaves the game | works, and the screen fades out. The original loads nothing any more, waits and ends at once |
| a window with text that outlives its scene (map, battle, map) | is drawn. The original uses memory that is no longer its own and can crash |
| commands that interrupt the map (loading, teleports, copies of events) thousands of times in a frame | end the game with a message. The stack of the original gets full |
| more than 64 hooks of a battle inside of each other: an event of a hook causes a hook, and so on | end the game with a message. In the original it is the stack that gets full, after some hundred of them. Hooks that cause themselves again never end in both |

**Comparing.** `reference/patch_games.py` and the set `patches` of `reference/scenarios.py`. The original
crashes or never ends with many wrong parameters; the list is in the docstring of `patch_games.py`,
and its kind `deadly` plays them with the port alone. `reference/mixed_games.py` has games with several
patches, fonts, languages and the debug menu together.

## 17. Fonts of a game

A game can bring fonts, `Font/Font` and `Font/Font2`, and pictures with texts can name others.
`engine::file_font` chooses the files (`load`, `reset`) and draws glyphs of any size and color;
`engine::font::Font` uses it and falls back to the built-in font for what the file does not have.
`fontfile/` reads the files. It replaces FreeType 2.15 and HarfBuzz and knows nothing of games.

```text
face::Face  -> sfnt (.ttf .ttc .otf .woff)  -> truetype: outlines, moved by the program of the font
 (FTFont)                                      cff.rs: outlines of the crate skrifa
                                               bitmaps.rs, color.rs: pictures and colored layers
            -> fnt (.fnt .fon), bdf (.bdf)  -> pictures of fixed sizes
raster, smooth: from an outline to a picture        shape: glyphs of a text (crate harfrust)
```

- Glyphs are black and white, as the original asks for them, so the hinting of a font decides each
  pixel. Therefore the programs in TrueType fonts run here (`truetype/interpreter`).
- `Font::new`, the built-in font alone, is for what the player has to be able to read: warnings, the
  counter of pictures, the texts in the debug menu.
- Texts with one color are not shaped and stand on the top of the line. That is how the original does it.
- The numbers have 64 bits, like `long` of FreeType on 64-bit systems.
- `harfrust` compares addresses of constants, so it has to be compiled in one unit (`codegen-units` in
  `Cargo.toml`, also in that of the app). A test looks after it.

**Different on purpose**

| case | here |
|---|---|
| damaged CFF fonts | skrifa treats mistakes in another way: another picture, or no font |
| accents of fonts with a mistake in GPOS or GSUB, Hebrew vowel points of Unifont | the tables are used as far as they can be read (6 of 980 fonts, 0.02 % of the texts) |
| programs of glyphs that run for very long, pictures of more than 2^24 pixels | the glyph is missing. Without its colored layers if only these are too large |
| PCF, Type 1, PFR and Mac fonts | are not read |
| text pictures with more than three fonts, one of them chosen by the game before the language changed | the font that was not used for the longest time loses the built-in font for what it does not have. In the original it can be any that was not used for 50 ms (the order of a hash table) |

**Comparing.** `reference/extra_games.py` makes games with fonts, tracker and GUS music, languages and the
debug menu. The fonts for it are not in the repository; `--fonts` names their folder.

## 18. Languages of a game

A game can have translations in the folder `Language`, one folder for each language, with a `Meta.ini`
(name, code, font), `.po` files, and any images, music, sounds and fonts of its own.

- `setup` finds them: `env.languages`. `env.language` is the chosen one, `None` for that of the game.
- `translation::select_language` changes it: for `--language` and the start (`scene::replace_with_title`)
  and for the scene of languages (`scene_language`), which the start, the title, the settings and an event
  can open. It reads the database and the map tree again and replaces their texts, clears the cache of
  images and chooses the fonts.
- `translation/po.rs` reads a `.po` file. A mistake in one ends the game with a message, as in the original.
- `Database::each_text` finds the texts of the database by the tables of `lcf`, so no field can be
  forgotten; `reference/check_lcf.py` compares them with the headers of the original.
- `translation/commands.rs` replaces messages, choices, names and texts of pictures in the commands of
  common events and battles at once, and of a map each time it is loaded (`map::setup_common`). Event
  pages that already run go on with their old commands.
- `GameFiles::language` is asked first for each file of the game, before the folder of the game itself.
- `env.code_page()` says what depends on the language: the glyphs of the built-in font, the keyboard
  for names. Texts of a translation are UTF-8, and a saved game notes that.

**Different on purpose**

| case | here |
|---|---|
| `--language` with a name in another case than the folder | finds the language. The original ends |
| another language during a battle or a battle animation on the map | it goes on. The original uses memory that is no longer its own, and can end |
| another language in an open shop | its messages change too. For the same reason those of the original can become any text |
| the name of a file becomes one outside of the game, such as `../../file` | there is no such file. The original opens it |
| texts that grow to more than 256 MB, because a short one stands for many long ones | the rest stays as it was |

**Comparing.** `reference/extra_games.py --kind translations`, and `engine/tests/translations.rs` with random
files and commands.
