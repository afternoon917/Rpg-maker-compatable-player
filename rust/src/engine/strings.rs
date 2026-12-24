//! String variables of the Maniac patch: `src/game_strings.cpp`. M6 adds the operations.

use std::collections::BTreeMap;

#[derive(Default)]
pub struct Strings {
    pub values: BTreeMap<i32, String>,
}

impl Strings {
    pub fn get(&self, id: i32) -> &str {
        self.values.get(&id).map_or("", String::as_str)
    }

    /// `SetData`
    pub fn set_save_data(&mut self, save: Vec<String>) {
        self.values = (1..).zip(save).collect();
    }

    /// `GetLcfData`
    pub fn save_data(&self) -> Vec<String> {
        let mut data = Vec::new();
        for (id, value) in &self.values {
            let index = (*id).max(1) as usize;
            if index >= data.len() {
                data.resize(index + 1, String::new());
            }
            data[index - 1] = value.clone();
        }
        data
    }
}
