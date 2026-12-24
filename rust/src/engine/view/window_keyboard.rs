//! Characters for the name of an actor: `src/window_keyboard.cpp`.

use super::window::Window;
use crate::engine::font::{Font, system_color};
use crate::engine::game::Game;
use crate::engine::input::Button;
use crate::engine::system::{self, Sfx};
use crate::engine::text_draw::{self, Align};
use crate::gfx::rect::Rect;

/// What a key does that has no character of its own
pub const DONE: &str = "<Done>";
pub const SPACE: &str = "SPACE";
pub const NEXT_PAGE: &str = "<Page>";

const ROWS: usize = 9;
const COLUMNS: usize = 10;
const ROW_SPACING: i32 = 16;
/// Where the cells begin in the contents. Not the border of the window: the original hides
/// it with two constants of this name.
const BORDER_X: i32 = 8;
const BORDER_Y: i32 = 4;
/// Steps over empty cells before the cursor is left on one, see [`WindowKeyboard::update`]
const MAX_STEPS: usize = 100;

/// `Mode`: which characters
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Hiragana,
    Katakana,
    Hangul1,
    Hangul2,
    ZhCn1,
    ZhCn2,
    ZhTw1,
    ZhTw2,
    RuCyrl,
    Letter,
    Symbol,
}

struct Layout {
    /// What the key shows that turns to this page
    key: &'static str,
    /// Empty cells are skipped.
    rows: [[&'static str; COLUMNS]; ROWS],
}

impl Page {
    fn layout(self) -> &'static Layout {
        match self {
            Self::Hiragana => &HIRAGANA,
            Self::Katakana => &KATAKANA,
            Self::Hangul1 => &HANGUL_1,
            Self::Hangul2 => &HANGUL_2,
            Self::ZhCn1 => &ZH_CN_1,
            Self::ZhCn2 => &ZH_CN_2,
            Self::ZhTw1 => &ZH_TW_1,
            Self::ZhTw2 => &ZH_TW_2,
            Self::RuCyrl => &RU_CYRL,
            Self::Letter => &LETTER,
            Self::Symbol => &SYMBOL,
        }
    }
}

const HIRAGANA: Layout = Layout {
    key: "<かな>",
    rows: [
        ["あ", "い", "う", "え", "お", "が", "ぎ", "ぐ", "げ", "ご"],
        ["か", "き", "く", "け", "こ", "ざ", "じ", "ず", "ぜ", "ぞ"],
        ["さ", "し", "す", "せ", "そ", "だ", "ぢ", "づ", "で", "ど"],
        ["た", "ち", "つ", "て", "と", "ば", "び", "ぶ", "べ", "ぼ"],
        ["な", "に", "ぬ", "ね", "の", "ぱ", "ぴ", "ぷ", "ぺ", "ぽ"],
        ["は", "ひ", "ふ", "へ", "ほ", "ぁ", "ぃ", "ぅ", "ぇ", "ぉ"],
        ["ま", "み", "む", "め", "も", "っ", "ゃ", "ゅ", "ょ", "ゎ"],
        ["や", "ゆ", "よ", "わ", "ん", "ー", "～", "・", "＝", "☆"],
        ["ら", "り", "る", "れ", "ろ", "ヴ", NEXT_PAGE, "", DONE, ""],
    ],
};

const KATAKANA: Layout = Layout {
    key: "<カナ>",
    rows: [
        ["ア", "イ", "ウ", "エ", "オ", "ガ", "ギ", "グ", "ゲ", "ゴ"],
        ["カ", "キ", "ク", "ケ", "コ", "ザ", "ジ", "ズ", "ゼ", "ゾ"],
        ["サ", "シ", "ス", "セ", "ソ", "ダ", "ヂ", "ヅ", "デ", "ド"],
        ["タ", "チ", "ツ", "テ", "ト", "バ", "ビ", "ブ", "ベ", "ボ"],
        ["ナ", "ニ", "ヌ", "ネ", "ノ", "パ", "ピ", "プ", "ペ", "ポ"],
        ["ハ", "ヒ", "フ", "ヘ", "ホ", "ァ", "ィ", "ゥ", "ェ", "ォ"],
        ["マ", "ミ", "ム", "メ", "モ", "ッ", "ャ", "ュ", "ョ", "ヮ"],
        ["ヤ", "ユ", "ヨ", "ワ", "ン", "ー", "～", "・", "＝", "☆"],
        ["ラ", "リ", "ル", "レ", "ロ", "ヴ", NEXT_PAGE, "", DONE, ""],
    ],
};

const HANGUL_1: Layout = Layout {
    key: "<앞P>",
    rows: [
        ["가", "갸", "거", "겨", "고", "교", "구", "계", "그", "기"],
        ["나", "냐", "너", "녀", "노", "뇨", "누", "뉴", "느", "녹"],
        ["다", "댜", "더", "뎌", "도", "됴", "두", "듀", "드", "디"],
        ["라", "랴", "러", "려", "로", "료", "루", "류", "르", "리"],
        ["마", "먀", "머", "며", "모", "묘", "무", "물", "므", "미"],
        ["바", "뱌", "버", "벼", "보", "뵤", "부", "뷰", "비", "밤"],
        ["사", "색", "서", "세", "소", "쇼", "수", "슈", "신", "심"],
        ["아", "야", "어", "여", "오", "요", "우", "유", "으", "이"],
        ["〜", "·", ".", "☆", SPACE, "", NEXT_PAGE, "", DONE, ""],
    ],
};

const HANGUL_2: Layout = Layout {
    key: "<뒤P>",
    rows: [
        ["자", "쟈", "저", "져", "조", "죠", "주", "쥬", "즈", "지"],
        ["차", "챠", "처", "쳐", "초", "쵸", "추", "츄", "츠", "치"],
        ["카", "캬", "커", "켜", "코", "쿄", "쿠", "큐", "크", "키"],
        ["타", "탸", "터", "텨", "토", "툐", "투", "튜", "트", "티"],
        ["파", "퍄", "퍼", "펴", "포", "표", "푸", "퓨", "프", "피"],
        ["하", "햐", "허", "혀", "호", "효", "후", "휴", "흐", "해"],
        ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
        ["진", "녘", "의", "민", "예", "건", "현", "운", "걔", "임"],
        ["영", "은", "성", "준", SPACE, "", NEXT_PAGE, "", DONE, ""],
    ],
};

const ZH_CN_1: Layout = Layout {
    key: "<翻页>",
    rows: [
        ["阿", "艾", "安", "奥", "巴", "拜", "班", "邦", "贝", "本"],
        ["比", "宾", "波", "伯", "布", "查", "达", "丹", "当", "道"],
        ["德", "登", "迪", "蒂", "丁", "度", "杜", "顿", "多", "厄"],
        ["尔", "恩", "法", "凡", "菲", "费", "芬", "佛", "弗", "夫"],
        ["盖", "格", "戈", "冈", "古", "哈", "海", "汉", "豪", "赫"],
        ["华", "霍", "基", "吉", "加", "杰", "捷", "金", "卡", "凯"],
        ["科", "克", "肯", "拉", "莱", "兰", "朗", "劳", "勒", "雷"],
        ["里", "利", "立", "丽", "莉", "林", "琳", "留", "隆", "鲁"],
        ["路", "伦", "罗", "洛", "律", "", NEXT_PAGE, "", DONE, ""],
    ],
};

const ZH_CN_2: Layout = Layout {
    key: "<前页>",
    rows: [
        ["玛", "迈", "曼", "梅", "美", "门", "米", "密", "明", "缪"],
        ["摩", "莫", "姆", "穆", "那", "娜", "纳", "奈", "南", "尼"],
        ["宁", "纽", "奴", "诺", "欧", "帕", "派", "佩", "皮", "普"],
        ["奇", "琪", "琼", "丘", "萨", "撒", "赛", "桑", "瑟", "森"],
        ["沙", "山", "珊", "史", "世", "斯", "丝", "司", "苏", "所"],
        ["索", "塔", "泰", "坦", "汤", "特", "提", "汀", "统", "瓦"],
        ["威", "维", "韦", "卫", "温", "沃", "乌", "西", "希", "夏"],
        ["辛", "修", "休", "雅", "亚", "林", "琳", "留", "隆", "鲁"],
        ["伊", "英", "尤", "则", "扎", "", NEXT_PAGE, "", DONE, ""],
    ],
};

const ZH_TW_1: Layout = Layout {
    key: "<翻頁>",
    rows: [
        ["泉", "聲", "咽", "危", "石", "日", "色", "冷", "青", "松"],
        ["薄", "暮", "空", "潭", "曲", "安", "禪", "制", "毒", "龍"],
        ["海", "內", "存", "知", "己", "天", "涯", "若", "比", "鄰"],
        ["滿", "階", "芳", "草", "綠", "一", "片", "杏", "花", "香"],
        ["恨", "無", "千", "日", "酒", "空", "斷", "九", "迴", "腸"],
        ["當", "路", "誰", "相", "假", "知", "音", "世", "所", "稀"],
        ["只", "應", "守", "寂", "寞", "還", "掩", "故", "園", "扉"],
        ["坐", "觀", "垂", "釣", "者", "－", "～", "’", "＝", "☆"],
        ["徒", "有", "羨", "魚", "情", "的", NEXT_PAGE, "", DONE, ""],
    ],
};

const ZH_TW_2: Layout = Layout {
    key: "<前頁>",
    rows: [
        ["幾", "行", "歸", "塞", "盡", "念", "爾", "獨", "何", "之"],
        ["暮", "雨", "相", "呼", "失", "寒", "塘", "欲", "下", "遲"],
        ["霞", "光", "連", "碧", "彩", "湖", "岸", "水", "連", "灘"],
        ["天", "地", "丹", "青", "繪", "人", "間", "錦", "秀", "看"],
        ["返", "景", "入", "深", "林", "復", "照", "青", "苔", "上"],
        ["中", "歲", "頗", "好", "道", "晚", "家", "南", "山", "睡"],
        ["興", "來", "每", "獨", "往", "勝", "事", "空", "自", "知"],
        ["遙", "夜", "泛", "清", "瑟", "－", "～", "’", "＝", "☆"],
        ["西", "風", "生", "翠", "蘿", "的", NEXT_PAGE, "", DONE, ""],
    ],
};

const RU_CYRL: Layout = Layout {
    key: "<Абвг>",
    rows: [
        ["А", "Б", "В", "Г", "Д", "а", "б", "в", "г", "д"],
        ["Е", "Ё", "Ж", "З", "И", "е", "ё", "ж", "з", "и"],
        ["Й", "К", "Л", "М", "Н", "й", "к", "л", "м", "н"],
        ["О", "П", "Р", "С", "Т", "о", "п", "р", "с", "т"],
        ["У", "Ф", "Х", "Ц", "Ч", "у", "ф", "х", "ц", "ч"],
        ["Ш", "Щ", "Ъ", "Ы", "Ь", "ш", "щ", "ъ", "ы", "ь"],
        ["Э", "Ю", "Я", "", "", "э", "ю", "я", "", ""],
        ["Ґ", "Є", "І", "Ї", "Ў", "ґ", "є", "і", "ї", "ў"],
        ["ʼ", "", "", "", "", "", NEXT_PAGE, "", DONE, ""],
    ],
};

const LETTER: Layout = Layout {
    key: "<Abcd>",
    rows: [
        ["A", "B", "C", "D", "E", "a", "b", "c", "d", "e"],
        ["F", "G", "H", "I", "J", "f", "g", "h", "i", "j"],
        ["K", "L", "M", "N", "O", "k", "l", "m", "n", "o"],
        ["P", "Q", "R", "S", "T", "p", "q", "r", "s", "t"],
        ["U", "V", "W", "X", "Y", "u", "v", "w", "x", "y"],
        ["Z", "", "", "", "", "z", "", "", "", ""],
        ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"],
        [SPACE, "", "", "", "", "", "", "", "", ""],
        ["", "", "", "", "", "", NEXT_PAGE, "", DONE, ""],
    ],
};

const SYMBOL: Layout = Layout {
    key: "<$A$B>",
    rows: [
        ["$A", "$B", "$C", "$D", "$E", "$a", "$b", "$c", "$d", "$e"],
        ["$F", "$G", "$H", "$I", "$J", "$f", "$g", "$h", "$i", "$j"],
        ["$K", "$L", "$M", "$N", "$O", "$k", "$l", "$m", "$n", "$o"],
        ["$P", "$Q", "$R", "$S", "$T", "$p", "$q", "$r", "$s", "$t"],
        ["$U", "$V", "$W", "$X", "$Y", "$u", "$v", "$w", "$x", "$y"],
        ["$Z", "", "", "", "", "$z", "", "", "", ""],
        ["", "", "", "", "", "", "", "", "", ""],
        ["", "", "", "", "", "", "", "", "", ""],
        ["", "", "", "", "", "", NEXT_PAGE, "", DONE, ""],
    ],
};

pub struct WindowKeyboard {
    pub window: Window,
    page: Page,
    /// The one that the key for pages turns to
    next_page: Page,
    /// What the key shows that ends the input
    done_text: &'static str,
    row: usize,
    column: usize,
}

impl WindowKeyboard {
    /// With the letters, until `set_pages`
    pub fn new(
        game: &Game,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        done_text: &'static str,
    ) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        let mut this = Self {
            window,
            page: Page::Letter,
            next_page: Page::Symbol,
            done_text,
            row: 0,
            column: 0,
        };
        this.refresh(game);
        this.update_cursor(game);
        this
    }

    /// `SetMode`
    pub fn set_pages(&mut self, game: &Game, page: Page, next_page: Page) {
        self.page = page;
        self.next_page = next_page;
        self.refresh(game);
        self.update_cursor(game);
    }

    /// `GetSelected`: a character, or [`DONE`], [`NEXT_PAGE`] or [`SPACE`].
    pub fn selected(&self) -> &'static str {
        self.page.layout().rows[self.row][self.column]
    }

    /// `GetKey`: what a cell shows
    fn key(&self, row: usize, column: usize) -> &'static str {
        match self.page.layout().rows[row][column] {
            NEXT_PAGE => self.next_page.layout().key,
            DONE => self.done_text,
            text => text,
        }
    }

    /// `GetItemRect`
    fn item_rect(&self, game: &Game, row: usize, column: usize) -> Rect {
        let (width, _) = self.window.contents_size();
        let column_spacing = (width - 2 * BORDER_X) / COLUMNS as i32;
        let font = Font::current(&game.env, &game.system.data);
        Rect::new(
            column as i32 * column_spacing + BORDER_X,
            row as i32 * ROW_SPACING + BORDER_Y,
            text_draw::size(&font, self.key(row, column)).width + 8,
            ROW_SPACING,
        )
    }

    fn update_cursor(&mut self, game: &Game) {
        let mut rect = self.item_rect(game, self.row, self.column);
        rect.y -= 2;
        self.window.cursor_rect = rect;
    }

    pub fn refresh(&mut self, game: &Game) {
        self.window.clear_contents();
        for row in 0..ROWS {
            for column in 0..COLUMNS {
                let rect = self.item_rect(game, row, column);
                let (at, color) = ((rect.x + 4, rect.y), system_color::DEFAULT);
                let key = self.key(row, column);
                self.window.draw_text(game, at, color, key, Align::Left);
            }
        }
    }

    /// Moves the cursor. The original calls itself again for an empty cell, so the keys count
    /// once more and the window is updated once more.
    pub fn update(&mut self, game: &mut Game) {
        let mut has_moved = false;
        for _ in 0..MAX_STEPS {
            self.window.update(game);
            has_moved |= self.step(game);
            if !self.selected().is_empty() {
                break;
            }
        }
        // The original never ends here if keys against each other hold the cursor on an
        // empty cell.
        if has_moved {
            system::se_play_system(game, Sfx::Cursor);
        }
        self.update_cursor(game);
    }

    /// One look at the keys. True if one of them counts.
    fn step(&mut self, game: &Game) -> bool {
        let mut has_moved = false;
        // Left, except when the key for right goes
        let mut skips_right = false;
        if self.window.active {
            let is_down = |button| game.input.is_repeated(button);
            if is_down(Button::Down) {
                has_moved = true;
                self.row = (self.row + 1) % ROWS;
            }
            if is_down(Button::Up) {
                has_moved = true;
                self.row = (self.row + ROWS - 1) % ROWS;
            }
            if is_down(Button::Right) {
                has_moved = true;
                self.column = (self.column + 1) % COLUMNS;
                skips_right = true;
            }
            if is_down(Button::Left) {
                has_moved = true;
                self.column = (self.column + COLUMNS - 1) % COLUMNS;
            }
        }

        // Wide fields: the keys for pages and the end of the input are always at the bottom right
        if self.column > 0 {
            let is_right_of_wide = (self.row == ROWS - 1
                && (self.column == COLUMNS - 3 || self.column == COLUMNS - 1))
                || self.key(self.row, self.column - 1) == SPACE;
            if is_right_of_wide {
                self.column = match skips_right {
                    true => (self.column + 1).min(COLUMNS - 1),
                    false => self.column - 1,
                };
            }
        }
        has_moved
    }
}
