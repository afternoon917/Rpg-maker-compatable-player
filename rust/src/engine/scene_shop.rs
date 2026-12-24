//! A shop: `src/scene_shop.cpp`.

use super::env::FPS;
use super::game::Game;
use super::input::Button;
use super::interpreter::BranchTarget;
use super::output;
use super::party::Party;
use super::scene;
use super::scene::SceneKind;
use super::scene_menu::MENU_WIDTH;
use super::scene_state::Scene;
use super::system::{self, Sfx};
use super::view::window::Window;
use super::view::window_gold::WindowGold;
use super::view::window_help::WindowHelp;
use super::view::window_item::Filter;
use super::view::window_shop::{Choice, WindowShop};
use super::view::window_shopbuy::WindowShopBuy;
use super::view::window_shopnumber::WindowShopNumber;
use super::view::window_shopparty::WindowShopParty;
use super::view::window_shopsell::WindowShopSell;
use super::view::window_shopstatus::WindowShopStatus;
use crate::lcf;

/// What the shop is told
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// IDs of the items. They need not exist.
    pub goods: Vec<i32>,
    /// 0 to 2: which texts of the database
    pub shop_type: i32,
    pub allow_buy: bool,
    pub allow_sell: bool,
    /// The event that wants to know whether something was bought or sold
    pub result: BranchTarget,
}

/// The branches of the command
pub const TRANSACTION: u8 = 0;
pub const NO_TRANSACTION: u8 = 1;

/// `ShopMode`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The commands, with the first greeting
    BuySellLeave,
    /// The commands again
    BuySellLeave2,
    Buy,
    BuyHowMany,
    /// The thanks after buying, for a second
    Bought,
    Sell,
    SellHowMany,
    Sold,
}

const LEFT_WIDTH: i32 = 184;
const RIGHT_WIDTH: i32 = 136;
const HEIGHT: i32 = 128;

pub struct SceneShop {
    offer: Offer,
    mode: Mode,
    /// Frames until the thanks are over
    timer: i32,
    did_transaction: bool,
    help: WindowHelp,
    buy: WindowShopBuy,
    number: WindowShopNumber,
    party: WindowShopParty,
    status: WindowShopStatus,
    gold: WindowGold,
    shop: WindowShop,
    sell: WindowShopSell,
    /// Over the whole width, behind the commands
    empty: Window,
    /// Over the list of the goods, behind the thanks
    empty2: Window,
}

/// `Enable`
fn enable(window: &mut Window, state: bool) {
    window.visible = state;
    window.active = state;
}

impl SceneShop {
    pub fn start(game: &mut Game, mut offer: Offer) -> Self {
        offer.goods.retain(|&item_id| {
            let is_valid = lcf::element(&game.env.db.items, item_id).is_some();
            if !is_valid {
                output::warning(format_args!("Removed invalid item {item_id} from shop"));
            }
            is_valid
        });

        let (x, y) = game.env.menu_offset;
        let help = WindowHelp::new(game, x, y, MENU_WIDTH, 32);
        let top = y + 32;
        let goods = offer.goods.clone();
        let mut buy = WindowShopBuy::new(game, x, top, LEFT_WIDTH, HEIGHT, goods);
        let mut number = WindowShopNumber::new(game, x, top, LEFT_WIDTH, HEIGHT);
        let right = x + LEFT_WIDTH;
        let party = WindowShopParty::new(game, right, top, RIGHT_WIDTH, 48);
        let mut status = WindowShopStatus::new(game, right, top + 48, RIGHT_WIDTH, 48);
        let gold = WindowGold::new(game, right, top + 48 + 48, RIGHT_WIDTH, 32);
        let shop_type = offer.shop_type;
        let shop = WindowShop::new(game, x, top + HEIGHT, MENU_WIDTH, 80, shop_type);
        let mut sell = WindowShopSell::new(game, x, top, MENU_WIDTH, HEIGHT);
        let empty = Window::new(game, x, top, MENU_WIDTH, HEIGHT);
        let empty2 = Window::new(game, x, top, LEFT_WIDTH, HEIGHT);

        enable(&mut buy.window, false);
        enable(&mut sell.items.window, false);
        enable(&mut number.window, false);
        status.window.visible = false;

        let mut this = Self {
            offer,
            mode: Mode::BuySellLeave,
            timer: 0,
            did_transaction: false,
            help,
            buy,
            number,
            party,
            status,
            gold,
            shop,
            sell,
            empty,
            empty2,
        };
        this.refresh_sell(game);
        let items = &mut this.sell.items;
        items.list.set_index(&mut items.window, 0);
        items.window.active = true;

        match (this.offer.allow_buy, this.offer.allow_sell) {
            (true, true) => this.set_mode(game, Mode::BuySellLeave),
            (true, false) => {
                this.shop.choice = Choice::Buy;
                this.set_mode(game, Mode::Buy);
            }
            (false, _) => {
                this.shop.choice = Choice::Sell;
                this.set_mode(game, Mode::Sell);
            }
        }
        this
    }

    /// The list of what can be sold, with the help text for its cursor
    fn refresh_sell(&mut self, game: &Game) {
        let items = &game.env.db.items;
        self.sell.items.refresh_with(
            game,
            Filter {
                includes: |item_id, is_empty| item_id > 0 || (is_empty && item_id == 0),
                // What has no price cannot be sold
                enables: |item_id| lcf::element(items, item_id).is_some_and(|item| item.price > 0),
            },
        );
        self.sell.items.update_help(game, &mut self.help);
    }

    fn set_mode(&mut self, game: &mut Game, mode: Mode) {
        use Mode::*;
        self.mode = mode;
        self.help.set_text(game, "");

        // The middle
        match mode {
            BuySellLeave | BuySellLeave2 => {
                self.empty.visible = true;
                enable(&mut self.sell.items.window, false);
            }
            Sell => {
                self.empty.visible = false;
                enable(&mut self.sell.items.window, true);
            }
            Buy | BuyHowMany | SellHowMany | Bought | Sold => {
                self.empty.visible = false;
                enable(&mut self.sell.items.window, false);
            }
        }

        // The right side
        let has_info = !matches!(mode, BuySellLeave | BuySellLeave2 | Sell);
        self.party.window.visible = has_info;
        self.status.window.visible = has_info;
        self.gold.window.visible = has_info;

        // The left side
        match mode {
            BuySellLeave | BuySellLeave2 => {
                enable(&mut self.buy.window, false);
                enable(&mut self.number.window, false);
                self.empty2.visible = false;
            }
            Sell => {
                self.refresh_sell(game);
                enable(&mut self.number.window, false);
                self.empty2.visible = false;
            }
            Buy => {
                self.buy.refresh(game);
                enable(&mut self.buy.window, true);
                enable(&mut self.number.window, false);
                self.empty2.visible = false;
            }
            BuyHowMany | SellHowMany => {
                self.number.refresh(game);
                enable(&mut self.buy.window, false);
                enable(&mut self.number.window, true);
            }
            Bought | Sold => {
                enable(&mut self.buy.window, false);
                enable(&mut self.number.window, false);
                self.empty2.visible = true;
                self.timer = FPS;
            }
        }

        self.shop.set_mode(game, mode);
    }

    fn update_command_selection(&mut self, game: &mut Game) {
        if game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
            scene::pop(game);
        } else if game.input.is_triggered(Button::Decision) {
            match self.shop.choice {
                Choice::Buy => self.set_mode(game, Mode::Buy),
                Choice::Sell => self.set_mode(game, Mode::Sell),
                Choice::Leave => scene::pop(game),
            }
        }
    }

    /// Back to the commands, or out if there is only one thing to do here
    fn leave_list(&mut self, game: &mut Game, has_commands: bool) {
        system::se_play_system(game, Sfx::Cancel);
        if has_commands {
            self.set_mode(game, Mode::BuySellLeave2);
        } else {
            scene::pop(game);
        }
    }

    /// Tells the windows on the right about which item they are.
    fn show_item(&mut self, game: &Game, item_id: i32) {
        self.status.set_item_id(game, item_id);
        self.party.set_item_id(game, item_id);
    }

    fn update_buy_selection(&mut self, game: &mut Game) {
        let item_id = self.buy.item_id();
        self.show_item(game, item_id);

        if game.input.is_triggered(Button::Cancel) {
            self.leave_list(game, self.offer.allow_sell);
        } else if game.input.is_triggered(Button::Decision) {
            if !WindowShopBuy::is_enabled(game, item_id) {
                system::se_play_system(game, Sfx::Buzzer);
                return;
            }
            system::se_play_system(game, Sfx::Decision);
            let price = lcf::element(&game.env.db.items, item_id).map_or(0, |item| item.price);
            let room = Party::max_item_count(&game.env, item_id);
            let mut max = room.saturating_sub(game.party.item_count(item_id));
            if price > 0 {
                max = max.min(game.party.data.gold / price);
            }
            self.number.set_data(item_id, max, price);
            self.set_mode(game, Mode::BuyHowMany);
        }
    }

    fn update_sell_selection(&mut self, game: &mut Game) {
        if game.input.is_triggered(Button::Cancel) {
            self.leave_list(game, self.offer.allow_buy);
        } else if game.input.is_triggered(Button::Decision) {
            let item = lcf::element(&game.env.db.items, self.sell.items.item_id());
            let (item_id, price) = item.map_or((0, 0), |item| (item.id, item.price));
            self.show_item(game, item_id);
            if price > 0 {
                system::se_play_system(game, Sfx::Decision);
                let count = game.party.item_count(item_id);
                self.number.set_data(item_id, count, price / 2);
                self.set_mode(game, Mode::SellHowMany);
            } else {
                system::se_play_system(game, Sfx::Buzzer);
            }
        }
    }

    fn update_number_input(&mut self, game: &mut Game) {
        let choice = self.shop.choice;
        if game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
            match choice {
                Choice::Buy => self.set_mode(game, Mode::Buy),
                Choice::Sell => self.set_mode(game, Mode::Sell),
                Choice::Leave => {}
            }
        } else if game.input.is_triggered(Button::Decision) {
            let (number, total) = (self.number.number, self.number.total());
            match choice {
                Choice::Buy => {
                    let item_id = self.buy.item_id();
                    game.party.gain_gold(&game.env, total.wrapping_neg());
                    game.party.add_item(&game.env, item_id, number);
                    self.gold.refresh(game);
                    self.buy.refresh(game);
                    self.status.refresh(game);
                    self.set_mode(game, Mode::Bought);
                }
                Choice::Sell => {
                    let item_id = self.sell.items.item_id();
                    game.party.gain_gold(&game.env, total);
                    game.party.remove_item(&game.env, item_id, number);
                    self.gold.refresh(game);
                    self.refresh_sell(game);
                    self.status.refresh(game);
                    self.set_mode(game, Mode::Sold);
                }
                Choice::Leave => {}
            }
            system::se_play_system(game, Sfx::Decision);
            self.did_transaction = true;
        }
    }
}

impl Scene for SceneShop {
    fn update(&mut self, game: &mut Game) {
        self.buy.update(game);
        self.buy.update_help(game, &mut self.help);
        self.sell.items.update(game);
        self.sell.items.update_help(game, &mut self.help);
        self.shop.update(game);
        self.number.update(game);
        self.party.update(game);

        match self.mode {
            Mode::BuySellLeave | Mode::BuySellLeave2 => self.update_command_selection(game),
            Mode::Buy => self.update_buy_selection(game),
            Mode::Sell => self.update_sell_selection(game),
            Mode::BuyHowMany | Mode::SellHowMany => self.update_number_input(game),
            Mode::Bought | Mode::Sold => {
                self.timer -= 1;
                if self.timer == 0 {
                    let next = match self.mode {
                        Mode::Bought => Mode::Buy,
                        _ => Mode::Sell,
                    };
                    self.set_mode(game, next);
                }
            }
        }
    }

    fn window(&self, index: usize) -> Option<&Window> {
        let windows = [
            &self.help.window,
            &self.buy.window,
            &self.number.window,
            &self.party.window,
            &self.status.window,
            &self.gold.window,
            &self.shop.window,
            &self.sell.items.window,
            &self.empty,
            &self.empty2,
        ];
        windows.get(index).copied()
    }

    fn suspend(&mut self, game: &mut Game, _next: SceneKind) {
        let branch = match self.did_transaction {
            true => TRANSACTION,
            false => NO_TRANSACTION,
        };
        self.offer.result.choose(game, branch);
    }
}
