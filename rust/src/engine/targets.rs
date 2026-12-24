//! Targets of teleport and escape skills: `src/game_targets.cpp`.

use crate::lcf::SaveTarget;

#[derive(Default)]
pub struct Targets {
    pub escape: SaveTarget,
    /// Sorted by the map
    pub teleports: Vec<SaveTarget>,
}

impl Targets {
    pub fn add_teleport_target(
        &mut self,
        map_id: i32,
        x: i32,
        y: i32,
        switch_on: bool,
        switch_id: i32,
    ) {
        let found = self.teleports.iter().position(|t| t.map_id == map_id);
        let index = found.unwrap_or_else(|| {
            // The id of the save data is the map as well
            self.teleports.push(SaveTarget {
                id: map_id,
                ..Default::default()
            });
            self.teleports.len() - 1
        });
        let target = &mut self.teleports[index];
        target.map_id = map_id;
        target.map_x = x;
        target.map_y = y;
        target.switch_on = switch_on;
        target.switch_id = switch_id;
        self.teleports.sort_by_key(|t| t.map_id);
    }

    pub fn remove_teleport_target(&mut self, map_id: i32) {
        let found = self.teleports.iter().position(|t| t.map_id == map_id);
        if let Some(index) = found {
            self.teleports.remove(index);
        }
    }

    pub fn set_escape_target(
        &mut self,
        map_id: i32,
        x: i32,
        y: i32,
        switch_on: bool,
        switch_id: i32,
    ) {
        let target = &mut self.escape;
        target.map_id = map_id;
        target.map_x = x;
        target.map_y = y;
        target.switch_on = switch_on;
        target.switch_id = switch_id;
    }

    /// The escape target is always first, also when it was never set.
    pub fn save_data(&self) -> Vec<SaveTarget> {
        let mut save = vec![self.escape.clone()];
        save.extend_from_slice(&self.teleports);
        save
    }

    /// Like in the original the old targets stay when a map loads a saved game.
    pub fn set_save_data(&mut self, save: Vec<SaveTarget>) {
        for target in save {
            match target.id {
                0 => self.escape = target,
                _ => self.teleports.push(target),
            }
        }
        self.teleports.sort_by_key(|target| target.map_id);
    }
}
