//! What the two windows of the debug menu list: `UpdateRangeListWindow`, `GetLastPage` and the
//! list of events.

use super::states::{ExecState, common_event_title, map_event_title};
use super::{Mode, SceneDebug};
use crate::engine::game::Game;
use crate::engine::view::window_varlist::{Mode as ListMode, highest_event_id, string_count};
use crate::lcf;

/// Rows of the left window
const ROWS: usize = 10;

/// A row and whether it can be chosen
type Row = (String, bool);

fn entry(text: impl Into<String>) -> Row {
    (text.into(), true)
}

impl SceneDebug {
    pub(super) fn update_range_window(&mut self, game: &mut Game) {
        let mut rows = self.range_rows(game);
        rows.truncate(ROWS);
        rows.resize(ROWS, entry(""));
        for (index, (text, is_enabled)) in rows.into_iter().enumerate() {
            self.range.set_text(game, index, text);
            self.range.set_enabled(game, index, is_enabled);
        }
    }

    fn range_rows(&mut self, game: &mut Game) -> Vec<Row> {
        let is_battle = game.is_battle_running();
        let db = &game.env.db;
        match self.mode {
            Mode::Main if self.range_page == 0 => vec![
                ("Save".into(), !is_battle),
                entry("Load"),
                entry("Switches"),
                entry("Variables"),
                entry(db.terms.gold.clone()),
                entry("Items"),
                ("Battle".into(), !is_battle),
                ("Goto Map".into(), !is_battle),
                entry("Full Heal"),
                entry("Level"),
            ],
            Mode::Main => vec![
                ("Move Speed".into(), !is_battle),
                entry("Call ComEvent"),
                (
                    "Call MapEvent".into(),
                    game.scenes.contains(crate::engine::scene::SceneKind::Map),
                ),
                ("Call BtlEvent".into(), is_battle),
                ("Strings".into(), game.env.is_patch_maniac()),
                entry("Pictures"),
                entry("Interpreter"),
                ("Open Menu".into(), !is_battle),
            ],
            Mode::Switch
            | Mode::Variable
            | Mode::Item
            | Mode::Battle
            | Mode::String
            | Mode::PictureTool
            | Mode::CallCommonEvent => self.range_of_ids(game, self.list_mode()),
            Mode::Map => match self.depth() {
                5.. => vec![
                    entry(format!("Map: {}", self.value_below(2))),
                    entry(format!("X: {}", self.value_below(1))),
                    entry("Y: "),
                ],
                4 => vec![entry(format!("Map: {}", self.value_below(1))), entry("X: ")],
                _ => self.range_of_ids(game, ListMode::Map),
            },
            Mode::CallMapEvent if self.depth() > 3 => {
                let Some(index) = game.event_index(self.value_below(1)) else {
                    return Vec::new();
                };
                let event = game.event(index);
                let page = event.active_page().map_or(0, |page| page.data.id);
                let base = &event.data.base;
                let enabled = if base.active { 'Y' } else { 'N' };
                let (id, name) = (event.data.id, &event.event.name);
                vec![
                    entry(format!("{id:04}: {name}")),
                    entry(format!("NumPages: {}", event.event.pages.len())),
                    entry(format!("ActvPage: {page}")),
                    entry(format!("Enabled: {enabled}")),
                    entry(format!("X: {}", base.position_x)),
                    entry(format!("Y: {}", base.position_y)),
                ]
            }
            Mode::CallMapEvent => self.range_of_ids(game, ListMode::MapEvent),
            Mode::Gold => vec![entry(db.terms.gold.clone())],
            Mode::FullHeal => vec![entry("Full Heal")],
            Mode::Level => vec![entry("Level")],
            Mode::MoveSpeed => vec![entry("Move Speed"), entry("Range: 1-7")],
            Mode::CallBattleEvent => match super::actions::active_troop(game) {
                Some(troop) => vec![
                    entry(troop.name.clone()),
                    entry(format!("TroopId: {}", troop.id)),
                    entry(format!("NumEnemies: {}", troop.members.len())),
                    entry(format!("NumPages: {}", troop.pages.len())),
                ],
                None => Vec::new(),
            },
            Mode::Interpreter => self.event_rows(game),
            Mode::Save | Mode::Load | Mode::OpenMenu => Vec::new(),
        }
    }

    /// `fillRange`: ten ranges of IDs
    fn range_of_ids(&self, game: &Game, kind: ListMode) -> Vec<Row> {
        let mut prefix = kind.prefix();
        let mut digits = 4;
        let count = kind.item_count(self.list.show_detail);
        // Switches and variables can go beyond the usual numbers
        if matches!(kind, ListMode::Switch | ListMode::Variable)
            && self.first_id(kind, self.range_page, 0) > 9999
        {
            digits = 5;
            prefix = &prefix[..1];
        }
        let elements = kind.num_elements(game);
        let rows = (0..ROWS as i32).map(|row| {
            let first = self.first_id(kind, self.range_page, row);
            if first > elements {
                return (String::new(), false);
            }
            let mut last = first.wrapping_add(count - 1);
            if elements > 0 && last > elements {
                last = elements;
            }
            entry(if digits == 4 {
                format!("{prefix}[{first:04}-{last:04}]")
            } else {
                format!("{prefix}[{first:05}...{:02}]", last % 100)
            })
        });
        rows.collect()
    }

    /// The events that run. On the first page the foreground one comes in the place of the
    /// first parallel one, which the original does not list.
    fn event_rows(&self, game: &Game) -> Vec<Row> {
        let mut rows = Vec::new();
        let mut skipped = (self.range_page * 10).max(0) as usize;
        let waits = |state: &ExecState| if state.wait_movement { "(W) " } else { "" };
        if self.range_page == 0 {
            let foreground = ExecState::foreground(game);
            rows.push(entry(format!("{}Main", waits(&foreground))));
            skipped = 1;
        }
        let Some(states) = &self.states else {
            return rows;
        };
        let events = states.events.iter().map(|(id, state)| {
            let index = game.event_index(*id);
            let name = index.map_or("", |index| &game.event(index).event.name);
            format!("{}EV{id:04}: {name}", waits(state))
        });
        let common_events = states.common_events.iter().map(|(id, state)| {
            let event = lcf::element(&game.env.db.commonevents, *id);
            let name = event.map_or("", |event| &event.name);
            format!("{}CE{id:04}: {name}", waits(state))
        });
        let free = ROWS - rows.len();
        let listed = events.chain(common_events).skip(skipped).take(free);
        rows.extend(listed.map(entry));
        rows
    }

    pub(super) fn last_page(&self, game: &Game) -> i32 {
        let db = &game.env.db;
        let count = |length: usize| i32::try_from(length).unwrap_or(i32::MAX);
        let party = || count(game.party.actor_ids().count());
        let elements = match self.mode {
            Mode::Main => return super::MENU.len() as i32 / 10,
            Mode::Switch => count(game.switches.size_with_limit()),
            Mode::Variable => count(game.variables.size_with_limit()),
            Mode::Item => count(db.items.len()),
            Mode::Battle => count(db.troops.len()),
            Mode::Map => game.env.tree.maps.last().map_or(0, |map| map.id),
            Mode::FullHeal => party() + 1,
            Mode::Level => party(),
            Mode::CallCommonEvent => count(db.commonevents.len()),
            Mode::CallMapEvent => highest_event_id(game),
            Mode::String => string_count(game),
            Mode::PictureTool => game.pictures.count(),
            Mode::Interpreter => {
                let states = self.states.as_ref();
                return states.map_or(0, |states| count(states.count()) / 10);
            }
            _ => 0,
        };
        match elements {
            1.. => (elements - 1) / 100,
            _ => 0,
        }
    }

    /// `UpdateDetailWindow`
    pub(super) fn update_detail(&mut self, game: &mut Game) {
        if self.mode == Mode::Interpreter {
            self.update_interpreter_window(game, self.selected_id());
        } else {
            self.list.update_list(game, self.selected_id());
        }
    }

    /// `RefreshDetailWindow`
    pub(super) fn refresh_detail(&mut self, game: &mut Game) {
        if self.mode == Mode::Interpreter {
            self.interpreter.refresh(game);
        } else {
            self.list.refresh(game);
        }
    }

    /// The event with the number `index` in the list, from 1
    pub(super) fn update_interpreter_window(&mut self, game: &Game, index: i32) {
        let shown = self.shown_event(game, index);
        let (title, state) = shown.unwrap_or_default();
        self.interpreter.set_state(title, state);
    }

    fn shown_event(&self, game: &Game, index: i32) -> Option<(String, ExecState)> {
        if index == 1 {
            let title = if game.is_battle_running() {
                "Foreground (Battle)"
            } else {
                "Foreground (Map)"
            };
            return Some((title.into(), ExecState::foreground(game)));
        }
        let states = self.states.as_ref()?;
        let at = usize::try_from(index).ok()?.checked_sub(1)?;
        if let Some((id, state)) = states.events.get(at).filter(|_| at < states.events.len()) {
            let found = game.event_index(*id)?;
            let title = map_event_title(*id, &game.event(found).event.name);
            return Some((title, state.clone()));
        }
        let at = at.checked_sub(states.events.len())?;
        let (id, state) = states.common_events.get(at)?;
        let event = lcf::element(&game.env.db.commonevents, *id)?;
        Some((common_event_title(*id, &event.name), state.clone()))
    }
}
