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
        todo!("Characters and system")
    }

    pub fn remove_teleport_target(&mut self, map_id: i32) {
        todo!("Characters and system")
    }

    pub fn set_escape_target(
        &mut self,
        map_id: i32,
        x: i32,
        y: i32,
        switch_on: bool,
        switch_id: i32,
    ) {
        todo!("Characters and system")
    }

    /// The escape target is always first, also when it was never set.
    pub fn save_data(&self) -> Vec<SaveTarget> {
        let mut save = vec![self.escape.clone()];
        save.extend_from_slice(&self.teleports);
        save
    }

    pub fn set_save_data(&mut self, save: Vec<SaveTarget>) {
        todo!("M4: game_targets.cpp SetSaveData")
    }
}
