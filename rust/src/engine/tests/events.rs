//! Interpreters that call each other.

use super::*;

/// An event at `x`, 9 that walks around fast. Its pages: switch or 0, trigger, commands
fn event_with_pages(id: i32, x: i32, pages: Vec<(i32, i32, Vec<EventCommand>)>) -> lcf::Event {
    let pages = (1..).zip(pages);
    let pages = pages.map(|(page_id, (switch_id, trigger, commands))| {
        let mut page = event(id, x, 9, trigger, commands).pages.remove(0);
        page.id = page_id;
        page.move_type = EventPage::MOVE_TYPE_RANDOM;
        page.move_frequency = 7;
        page.condition.flags.switch_a = switch_id != 0;
        page.condition.switch_a_id = switch_id.max(1);
        page
    });
    lcf::Event {
        pages: pages.collect(),
        ..event(id, x, 9, 0, vec![])
    }
}

/// Parallel and foreground events that call pages of others, switch off their own page while
/// they run, erase themselves inside of a call and are called in the middle of loops.
#[test]
fn nested_calls() {
    use EventPage as P;
    let [on, off, flip] = [0, 1, 2];
    let set_switch = |id, mode| command(EventCommand::CONTROL_SWITCHES, &[0, id, id, mode]);
    let call_page = |event_id, page| command(EventCommand::CALL_EVENT, &[1, event_id, page]);
    let call_common = |id| command(EventCommand::CALL_EVENT, &[0, id]);
    let wait = |tenths| command(EventCommand::WAIT, &[tenths]);
    let erase = || command(EventCommand::ERASE_EVENT, &[]);
    // `Call event` knows the event that runs as 10005
    let this_event = 10005;

    let mut database = database();
    let common = vec![
        count(1),
        call_page(3, 2),
        call_page(this_event, 1),
        count(2),
        wait(2),
    ];
    database.commonevents = vec![
        common_event(1, CommonEvent::TRIGGER_CALL, 0, common),
        common_event(
            2,
            CommonEvent::TRIGGER_PARALLEL,
            1,
            vec![count(3), call_common(1), wait(1)],
        ),
        common_event(
            3,
            CommonEvent::TRIGGER_AUTOMATIC,
            2,
            vec![count(4), set_switch(2, off), call_page(4, 1)],
        ),
    ];
    let looping = vec![
        command(EventCommand::LOOP, &[]),
        count_in(1, 5),
        text_command(EventCommand::CALL_EVENT, 1, "", &[1, 3, 2]),
        text_command(EventCommand::WAIT, 1, "", &[1]),
        text_command(EventCommand::CONTROL_SWITCHES, 1, "", &[0, 1, 1, flip]),
        command(EventCommand::END_LOOP, &[]),
    ];
    // Switches its own page twice in a frame
    let changing = vec![
        count(6),
        call_common(1),
        set_switch(3, on),
        count(7),
        wait(1),
    ];
    let changing_back = vec![count(8), wait(4), set_switch(3, off), count(9)];
    let erased_in_call = vec![count(10), set_switch(2, on), erase(), count(11)];
    let foreground = vec![
        count(12),
        wait(3),
        call_page(1, 1),
        call_page(4, 2),
        erase(),
        count(13),
    ];
    let never_active = vec![count(14), call_common(1)];
    let events = vec![
        event_with_pages(
            1,
            3,
            vec![
                (0, P::TRIGGER_PARALLEL, changing),
                (3, P::TRIGGER_PARALLEL, changing_back),
            ],
        ),
        event_with_pages(2, 5, vec![(0, P::TRIGGER_PARALLEL, looping)]),
        event_with_pages(
            3,
            7,
            vec![
                (0, P::TRIGGER_ACTION, vec![]),
                (1, P::TRIGGER_PARALLEL, erased_in_call),
            ],
        ),
        event_with_pages(
            4,
            9,
            vec![
                (0, P::TRIGGER_AUTO_START, foreground),
                (9, P::TRIGGER_ACTION, never_active),
            ],
        ),
    ];
    let game = compare_with_original(&Case {
        frames: 1500,
        keys: taps,
        ..Case::new("nested", &database, vec![map_with(events)])
    });
    let counts: Vec<i32> = (1..=14).map(|id| game.variables.get(id)).collect();
    assert!(
        counts.iter().filter(|count| **count > 0).count() > 9,
        "{counts:?}"
    );
}
