//! `src/flow.c`: pattern loops, jumps and breaks. The scan of the song and the player both
//! follow them.

use super::format::{CHANNELS, Song, flow_mode};

#[derive(Clone, Copy, Default)]
pub struct Loop {
    pub start: i32,
    pub count: i32,
}

/// `struct flow_control`
#[derive(Clone)]
pub struct Flow {
    pub pbreak: bool,
    pub jump: i32,
    pub delay: i32,
    pub jumpline: i32,
    pub loop_dest: i32,
    pub loop_param: i32,
    pub loop_start: i32,
    pub loop_count: i32,
    pub loop_active_num: i32,
    pub rowdelay: i32,
    pub rowdelay_set: u32,
    pub num_rows: i32,
    pub end_point: i32,
    pub loops: [Loop; CHANNELS],
}

pub const ROWDELAY_ON: u32 = 1;
pub const ROWDELAY_FIRST_FRAME: u32 = 2;

impl Flow {
    /// `reset_flow`
    pub fn new() -> Self {
        Self {
            pbreak: false,
            jump: -1,
            delay: 0,
            jumpline: 0,
            loop_dest: -1,
            loop_param: -1,
            loop_start: -1,
            loop_count: 0,
            loop_active_num: 0,
            rowdelay: 0,
            rowdelay_set: 0,
            num_rows: 0,
            end_point: 0,
            loops: [Loop::default(); CHANNELS],
        }
    }

    pub fn reset_loops(&mut self) {
        self.loop_start = -1;
        self.loop_count = 0;
        self.loops.fill(Loop::default());
    }

    /// `libxmp_process_pattern_loop`
    pub fn pattern_loop(&mut self, song: &Song, chn: usize, row: i32, param: i32) {
        let global_target = song.has_flow_mode(flow_mode::GLOBAL_TARGET);
        let global_count = song.has_flow_mode(flow_mode::GLOBAL_COUNT);
        let Some(channel) = self.loops.get_mut(chn) else {
            return;
        };
        let start = if global_target {
            &mut self.loop_start
        } else {
            &mut channel.start
        };
        let count = if global_count {
            &mut self.loop_count
        } else {
            &mut channel.count
        };
        self.loop_param = param;
        let mut looped = false;
        if param == 0 {
            *start = row;
            // Fast Tracker 2 also starts the next pattern there
            if song.has_quirk(super::format::quirk::FT2BUGS) {
                self.jumpline = row;
            }
        } else {
            if *start < 0 {
                *start = 0;
            }
            if *count != 0 {
                *count -= 1;
                if *count != 0 {
                    self.loop_dest = *start;
                    looped = true;
                } else {
                    if song.has_flow_mode(flow_mode::END_ADVANCES) {
                        *start = row.wrapping_add(1);
                    }
                    self.loop_active_num -= 1;
                }
            } else {
                *count = param;
                self.loop_dest = *start;
                self.loop_active_num += 1;
                looped = true;
            }
        }
        if looped && self.pbreak {
            if song.has_flow_mode(flow_mode::UNSET_BREAK) && self.jump < 0 {
                self.pbreak = false;
            }
            if song.has_flow_mode(flow_mode::UNSET_JUMP) && self.jump >= 0 {
                self.pbreak = false;
                self.jump = -1;
            }
        }
    }

    /// `libxmp_process_pattern_jump`
    pub fn pattern_jump(&mut self, song: &Song, order: i32) {
        if song.has_flow_mode(flow_mode::DELAY_JUMP) && self.loop_dest >= 0 {
            return;
        }
        self.pbreak = true;
        self.jump = order;
        if !song.has_flow_mode(flow_mode::JUMP_NO_ROW_SET) {
            self.jumpline = 0;
        }
    }

    /// `libxmp_process_pattern_break`
    pub fn pattern_break(&mut self, song: &Song, row: i32) {
        if song.has_flow_mode(flow_mode::DELAY_BREAK) && self.loop_dest >= 0 {
            return;
        }
        self.pbreak = true;
        self.jumpline = row;
    }
}
