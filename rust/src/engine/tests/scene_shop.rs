//! The shop with all its windows, the command that opens it and the inn.

use super::scene_menu::{ENGINES, images, menu_case, menu_database, party, presses};
use super::*;
use crate::engine::scene::SceneKind;

const SWORD: i32 = 1;
const TWO_HANDED: i32 = 2;
const SHIELD: i32 = 3;
const ARMOR: i32 = 4;
const HELMET: i32 = 5;
/// Has no price
const RING: i32 = 6;
/// The party can have 5 of them.
const MEDICINE: i32 = 7;
/// Costs 1, and the party can have 200
const DAGGER: i32 = 8;
/// Only for some
const CROWN: i32 = 9;

fn shop_database(ldb_id: i32) -> Database {
    let mut database = menu_database(ldb_id);
    database.items[RING as usize - 1].price = 0;
    let dagger = &mut database.items[DAGGER as usize - 1];
    (dagger.price, dagger.easyrpg_max_count) = (1, 200);
    let terms = &mut database.terms;
    let sets = [
        [
            &mut terms.shop_greeting1,
            &mut terms.shop_regreeting1,
            &mut terms.shop_buy1,
            &mut terms.shop_sell1,
            &mut terms.shop_leave1,
            &mut terms.shop_buy_select1,
            &mut terms.shop_buy_number1,
            &mut terms.shop_purchased1,
            &mut terms.shop_sell_select1,
            &mut terms.shop_sell_number1,
            &mut terms.shop_sold1,
        ],
        [
            &mut terms.shop_greeting2,
            &mut terms.shop_regreeting2,
            &mut terms.shop_buy2,
            &mut terms.shop_sell2,
            &mut terms.shop_leave2,
            &mut terms.shop_buy_select2,
            &mut terms.shop_buy_number2,
            &mut terms.shop_purchased2,
            &mut terms.shop_sell_select2,
            &mut terms.shop_sell_number2,
            &mut terms.shop_sold2,
        ],
        [
            &mut terms.shop_greeting3,
            &mut terms.shop_regreeting3,
            &mut terms.shop_buy3,
            &mut terms.shop_sell3,
            &mut terms.shop_leave3,
            &mut terms.shop_buy_select3,
            &mut terms.shop_buy_number3,
            &mut terms.shop_purchased3,
            &mut terms.shop_sell_select3,
            &mut terms.shop_sell_number3,
            &mut terms.shop_sold3,
        ],
    ];
    let names = [
        "Hello",
        "Again",
        "Buy",
        "Sell",
        "Leave",
        "Which?",
        "How many?",
        "Thanks",
        "What?",
        "All?",
        "Sold",
    ];
    for (set, terms) in (1..).zip(sets) {
        for (term, name) in terms.into_iter().zip(names) {
            *term = format!("{name} {set}");
        }
    }
    database
}

/// Opens a shop with its branches: variable `variable` counts the transactions, the next one
/// the visits without.
fn open_shop(mode: i32, shop_type: i32, goods: &[i32], variable: i32) -> Vec<EventCommand> {
    let parameters = [&[mode, shop_type, 1, 0][..], goods].concat();
    vec![
        command(EventCommand::OPEN_SHOP, &parameters),
        command(EventCommand::TRANSACTION, &[]),
        count_in(1, variable),
        command(EventCommand::NO_TRANSACTION, &[]),
        count_in(1, variable + 1),
        command(EventCommand::END_SHOP, &[]),
    ]
}

fn items(item_id: i32, amount: i32) -> EventCommand {
    command(EventCommand::CHANGE_ITEMS, &[0, 0, item_id, 0, amount])
}

fn gold(amount: i32) -> EventCommand {
    command(EventCommand::CHANGE_GOLD, &[0, 0, amount])
}

fn equip(actor_id: i32, item_id: i32) -> EventCommand {
    command(
        EventCommand::CHANGE_EQUIPMENT,
        &[1, actor_id, 0, 0, item_id],
    )
}

use Button::{Cancel as X, Decision as O, Down as D, Left as L, Right as R, Up as U};
/// Nothing in a shop: to wait
const W: Button = Button::Shift;
/// The thanks take a second.
const THANKS: [Button; 11] = [W, D, W, O, W, X, W, W, W, W, W];

/// Buying and selling with all commands, numbers and limits
#[test]
fn buy_and_sell() {
    for (ldb_id, options) in ENGINES {
        let database = shop_database(ldb_id);
        let goods = [
            SWORD, TWO_HANDED, SHIELD, ARMOR, 0, HELMET, RING, MEDICINE, DAGGER, CROWN, 99,
        ];
        let mut commands = vec![
            gold(2000),
            items(MEDICINE, 2),
            items(RING, 1),
            items(SHIELD, 1),
            party(0, 3),
            party(0, 4),
            party(0, 5),
        ];
        commands.extend(open_shop(0, 0, &goods, 1));
        let game = compare_with_original(&Case {
            frames: 1300,
            options,
            keys: |frame| {
                // The commands: around and then buy
                let commands = [U, D, D, D, D, O];
                // The list: the last item, around, pages
                let list = [U, D, D, D, D, D, D, D, D, Button::PageUp, Button::PageDown];
                let ends = [D, D, W, W, Button::ScrollDown, Button::ScrollUp];
                // A number of swords: all keys, then back
                let number = [O, R, R, L, U, D, U, U, L, L, D, D, R, X];
                // Two swords
                let buy = [O, R, O];
                // Medicine: room for 3 more, then none
                let medicine = [D, D, D, D, D, D, O, U, U, O];
                // What has no price, and what has 200 places
                let free = [U, O, U, O];
                let daggers = [D, D, O, U, U, U, R, O];
                // Back to the commands and to the list of what the party has
                let sell = [X, D, O];
                // The ring cannot be sold. Medicine, but not after all; the shield is gone
                let shield = [D, O, R, O, X, U, O, O];
                // Some medicine, then many daggers, which bring nothing
                let potions = [D, L, O, U, R, L, O];
                let knives = [R, O, D, U, U, O];
                // Out
                let end = [X, D, O];
                let keys = [
                    &commands[..],
                    &list,
                    &ends,
                    &[Button::PageUp],
                    &number,
                    &buy,
                    &THANKS,
                    &medicine,
                    &THANKS,
                    &[O, W],
                    &free,
                    &THANKS,
                    &daggers,
                    &THANKS,
                    &sell,
                    &shield,
                    &THANKS,
                    &potions,
                    &THANKS,
                    &knives,
                    &THANKS,
                    &end,
                ];
                presses(frame, &keys.concat())
            },
            ..menu_case("shop", &database, commands)
        });
        assert_eq!(game.scenes.shown, SceneKind::Map, "{ldb_id}");
        assert_eq!(game.variables.get(1), 1, "{ldb_id}");
        assert_eq!(game.party.data.gold, 1703, "{ldb_id}");
        let counts = [SWORD, SHIELD, RING, MEDICINE, DAGGER].map(|id| game.party.item_count(id));
        assert_eq!(counts, [2, 0, 12, 1, 11], "{ldb_id}");
    }
}

/// Every text set, only buying or only selling, the face of messages on both sides, no money,
/// no goods and nothing to sell
#[test]
fn small_shops() {
    for (ldb_id, options) in ENGINES {
        let database = shop_database(ldb_id);
        let face = |right, flip| {
            text_command(
                EventCommand::CHANGE_FACE_GRAPHIC,
                0,
                "faces",
                &[5, right, flip],
            )
        };
        let mut commands = Vec::new();
        // Leaves at once, by the command and by the key
        commands.extend(open_shop(0, 1, &[SWORD], 1));
        commands.push(face(0, 0));
        commands.extend(open_shop(0, 2, &[SWORD], 3));
        commands.push(face(1, 1));
        // Only buying, without money; only selling, without things
        commands.extend(open_shop(1, 1, &[SWORD, SHIELD], 5));
        commands.extend(open_shop(2, 2, &[SWORD], 7));
        commands.push(face(0, 1));
        // Numbers of modes and types that the editor does not know, and no goods
        commands.extend(open_shop(3, 5, &[], 9));
        commands.extend(open_shop(1, 0, &[0, 99], 11));
        // Commands to buy and sell in an empty shop with things to sell
        commands.push(items(MEDICINE, 1));
        commands.extend(open_shop(0, 0, &[], 13));
        commands.extend(open_shop(2, 0, &[], 15));
        let game = compare_with_original(&Case {
            frames: 1100,
            options,
            keys: |frame| {
                let leave = [U, W, O, W, W, W, D, X, W, W, W];
                // No money: the buzzer
                let no_money = [O, D, O, W, X, W, W, W];
                let nothing = [O, D, W, X, W, W, W];
                let odd = [D, U, O, W, X, W, W, W];
                let empty = [O, W, X, W, W, W];
                let both = [O, D, W, O, X, D, O, O, W, X, X, W, X, W, W, W];
                let only_sell = [O, U, O, R, O];
                let keys = [
                    &leave[..],
                    &no_money,
                    &nothing,
                    &odd,
                    &empty,
                    &both,
                    &only_sell,
                    &THANKS,
                    &[X],
                ];
                presses(frame, &keys.concat())
            },
            ..menu_case("small-shops", &database, commands)
        });
        assert_eq!(game.scenes.shown, SceneKind::Map, "{ldb_id}");
        let visits: Vec<i32> = (1..=16).map(|id| game.variables.get(id)).collect();
        assert_eq!(visits[..14], [0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1]);
        assert_eq!(visits[14..], [1, 0]);
    }
}

/// The signs for better, worse, equal and worn, also with two weapons, weapons for two hands
/// and equipment that depends on the class
#[test]
fn signs_of_the_party() {
    let goods = [
        SWORD, TWO_HANDED, SHIELD, ARMOR, HELMET, RING, DAGGER, CROWN, MEDICINE,
    ];
    let cases = [(2000, false), (2003, false), (2003, true)];
    for (number, (ldb_id, by_class)) in cases.into_iter().enumerate() {
        let mut database = shop_database(ldb_id);
        if by_class {
            database.system.equipment_setting = 1;
        }
        // Some better, some worse in all four values
        for (number, item) in (1..).zip(&mut database.items) {
            let sign = if number % 2 == 0 { -1 } else { 1 };
            item.atk_points1 = sign * 3 * number;
            item.def_points1 = 2 * number;
        }
        // A shield is better than nothing, but not than this weapon for two hands.
        database.items[SHIELD as usize - 1].def_points1 = 20;
        database.items[TWO_HANDED as usize - 1].atk_points1 = 50;
        database.items[CROWN as usize - 1].actor_set = vec![false, true, false, true];
        database.items[CROWN as usize - 1].class_set = vec![false, true];
        database.items[HELMET as usize - 1].atk_points1 = 1200;
        let mut commands = vec![gold(9999), party(0, 3), party(0, 4), party(0, 5)];
        // Actor 2 has two weapons.
        commands.extend([equip(1, SWORD), equip(2, DAGGER), equip(2, SWORD)]);
        commands.extend([equip(3, TWO_HANDED), equip(4, SHIELD), equip(4, RING)]);
        // 1200 points in a slot count as 999.
        commands.push(equip(1, HELMET));
        commands.extend([items(SWORD, 3), items(TWO_HANDED, 99), items(HELMET, 2)]);
        if number > 0 {
            commands.push(command(EventCommand::CHANGE_CLASS, &[1, 1, 2, 0, 0, 0, 0]));
        }
        commands.extend(open_shop(0, 0, &goods, 1));
        compare_with_original(&Case {
            frames: 700,
            keys: |frame| {
                let mut keys = vec![O];
                for _ in 0..9 {
                    // Long enough for all poses
                    keys.extend([W, W, W, W, W, W, W, W, D]);
                }
                // The signs stay while selling
                keys.extend([X, D, O, R, D, O, W, W, W, X, X, X]);
                presses(frame, &keys)
            },
            ..menu_case("signs", &database, commands)
        });
    }
}

/// A list that scrolls, a larger screen, charsets that are large or missing and a system
/// graphic that is stretched
#[test]
fn large_screens_and_missing_images() {
    let mut database = shop_database(2003);
    database.actors[0].character_name = "nothing".into();
    database.actors[1].character_name = "$large".into();
    database.actors[1].character_index = 5;
    database.system.message_stretch = 0;
    let goods: Vec<i32> = (0..30).map(|number| number % 9 + 1).collect();
    let mut commands = vec![gold(999_999)];
    for item_id in 1..=9 {
        commands.push(items(item_id, 150));
    }
    commands.extend(open_shop(0, 0, &goods, 1));
    let mut case = menu_case("large-shop", &database, commands);
    case.files
        .push(("CharSet/$large.png", images()[2].1.clone()));
    case.files
        .push(("EasyRPG.ini", b"[Game]\nFakeResolution=1\n".to_vec()));
    case.files
        .push(super::drawing_map::screen_of_size(416, 288));
    case.frames = 600;
    case.keys = |frame| {
        let down = [D; 9];
        let mut keys = vec![O];
        keys.extend(down);
        keys.extend([Button::PageDown; 4]);
        keys.extend([Button::PageUp, U, U, U, X, D, O]);
        keys.extend(down);
        keys.extend([R, D, D, Button::PageDown, O, U, W, O]);
        keys.extend(THANKS);
        keys.extend([X, X]);
        presses(frame, &keys)
    };
    compare_with_original(&case);
}

/// A held key: a list scrolls on in the frame in which it has arrived, and the help window
/// keeps the text of the place where it was for a moment.
#[test]
fn held_keys_scroll_the_lists() {
    let mut database = shop_database(2000);
    let sword = database.items[SWORD as usize - 1].clone();
    let first = database.items.len() as i32 + 1;
    let many: Vec<i32> = (first..first + 24).collect();
    for &id in &many {
        let mut item = sword.clone();
        (item.id, item.description) = (id, format!("What number {id} does"));
        database.items.push(item);
    }
    let mut commands: Vec<_> = many.iter().map(|&id| items(id, 1)).collect();
    commands.extend(open_shop(0, 0, &many, 1));
    compare_with_original(&Case {
        frames: 500,
        keys: |frame| match frame {
            // Buy: down and up again
            12 => vec![O],
            40..100 => vec![D],
            110..150 => vec![U],
            // Sell: down, over to the other column, up
            160 => vec![X],
            172 => vec![D],
            184 => vec![O],
            200..270 => vec![D],
            280..330 => vec![R],
            340..400 => vec![U],
            410 | 422 => vec![X],
            _ => vec![],
        },
        ..menu_case("shop-held", &database, commands)
    });
}

/// The inn with its choice, its price and the gold window, in both sets of texts
#[test]
fn inn() {
    for (ldb_id, options) in ENGINES {
        let mut database = shop_database(ldb_id);
        let terms = &mut database.terms;
        for (term, text) in [
            (&mut terms.inn_a_greeting_1, "A night for %V%U"),
            (&mut terms.inn_a_greeting_2, "a night."),
            (&mut terms.inn_a_greeting_3, "Do you stay?"),
            (&mut terms.inn_a_accept, "Stay"),
            (&mut terms.inn_a_cancel, "Go"),
            (&mut terms.inn_b_greeting_1, "Bed:"),
            (&mut terms.inn_b_greeting_2, "only."),
            (&mut terms.inn_b_greeting_3, "Well?"),
            (&mut terms.inn_b_accept, "Sleep"),
            (&mut terms.inn_b_cancel, "Walk"),
        ] {
            *term = text.into();
        }
        let inn = |kind, price, variable| {
            [
                command(EventCommand::SHOW_INN, &[kind, price, 1]),
                command(EventCommand::STAY, &[]),
                count_in(1, variable),
                command(EventCommand::NO_STAY, &[]),
                count_in(1, variable + 1),
                command(EventCommand::END_INN, &[]),
            ]
        };
        let hurt = command(EventCommand::CHANGE_HP, &[0, 0, 1, 0, 30, 0]);
        let face = text_command(EventCommand::CHANGE_FACE_GRAPHIC, 0, "faces", &[2, 0, 0]);
        let mut commands = vec![gold(100), hurt.clone()];
        commands.extend(inn(0, 60, 1));
        commands.push(face);
        commands.extend(inn(1, 60, 3));
        commands.extend(inn(1, 25, 5));
        commands.push(hurt);
        commands.extend(inn(0, 0, 7));
        compare_with_original(&Case {
            frames: 900,
            options,
            keys: |frame| match frame % 60 {
                // Too expensive the second time: the buzzer, then the other answer
                0 => vec![O],
                30 if frame % 120 == 30 => vec![D],
                45 if frame % 120 == 45 => vec![O],
                _ => vec![],
            },
            ..menu_case("shop-inn", &database, commands)
        });
    }
}
