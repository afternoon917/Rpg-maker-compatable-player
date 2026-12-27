//! Operations of commands that the scene has to do: `src/async_op.h`.

use super::transition;

/// "No operation" is `None` in an `Option<AsyncOp>`.
#[derive(Clone, Debug, PartialEq)]
pub enum AsyncOp {
    ShowScreen(transition::Type),
    EraseScreen(transition::Type),
    CallInn,
    QuickTeleport {
        map_id: i32,
        x: i32,
        y: i32,
    },
    ToTitle,
    ExitGame,
    /// `Terminate battle`, which only the scene of a battle does. `result` is a
    /// `BattleResult` as a number.
    TerminateBattle {
        result: i32,
    },
    /// Without a menu. `result_var` is the variable that gets 1 if it worked, or not above 0.
    Save {
        slot: i32,
        result_var: i32,
    },
    /// Without a menu, while the map is shown
    Load {
        slot: i32,
    },
    Yield,
    YieldRepeat,
    CloneMapEvent {
        map_id: i32,
        source: i32,
        x: i32,
        y: i32,
        target: i32,
        name: String,
    },
    DestroyMapEvent {
        target: i32,
    },
}

/// Where `map::update` was interrupted (`MapUpdateAsyncContext`).
#[derive(Clone, Debug, PartialEq)]
pub struct MapUpdateAsyncContext {
    pub op: AsyncOp,
    pub at: SuspendedAt,
}

/// IDs, not indexes: the operation can load another map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuspendedAt {
    CommonEvent(i32),
    MapEvent(i32),
    Foreground,
    Message,
}
