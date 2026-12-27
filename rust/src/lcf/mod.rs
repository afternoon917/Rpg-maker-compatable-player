//! Data files of RPG Maker 2000/2003: reading, writing and default values.
//!
//! The types and the tables of their fields are generated from the tables of liblcf. A file is
//! read and written as liblcf does it, including damaged files as far as that is defined.

mod generated;
mod raw;
mod reader;
mod record;
mod writer;
mod xml;

use crate::text::Encoding;
pub use generated::*;
pub(crate) use reader::Reader;
use record::{Record, Value, each_text, write_fields};
pub(crate) use writer::Writer;
use xml::XmlWriter;

/// The program that a file is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Rm2k,
    Rm2k3,
}

/// Why a file was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error(pub(crate) &'static str);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

const MAP_HEADER: &str = "LcfMapUnit";
const MAP_TREE_HEADER: &str = "LcfMapTree";
const DATABASE_HEADER: &str = "LcfDataBase";
const SAVE_HEADER: &str = "LcfSaveData";

/// Reads the header. Only its length has to be right, as in the original; `error` is its text
/// for another one.
fn open<'a>(
    data: &'a [u8],
    encoding: Encoding,
    header: &str,
    error: &'static str,
) -> Result<Reader<'a>> {
    let mut reader = Reader::new(data, encoding);
    let size = reader.int();
    if reader.text_over(&mut Vec::new(), size.into())?.len() != header.len() {
        return Err(Error(error));
    }
    Ok(reader)
}

fn create(header: &str, engine: Engine, encoding: Encoding) -> Writer {
    let mut writer = Writer::new(engine, encoding);
    writer.sized(|writer| writer.text(header));
    writer
}

fn to_xml(name: &str, value: &dyn Value, engine: Engine) -> String {
    let mut xml = XmlWriter::new(engine);
    xml.element(name, None, |xml| value.write_xml(xml));
    xml.finish()
}

/// Map files (`MapNNNN.lmu`).
impl Map {
    /// Reads the content of a file. Texts are in `encoding`.
    pub fn read(data: &[u8], encoding: Encoding) -> Result<Self> {
        let mut reader = open(
            data,
            encoding,
            MAP_HEADER,
            "This is not a valid RPG2000 map.",
        )?;
        let mut map = Self::default();
        map.read(&mut reader, 0)?;
        Ok(map)
    }

    /// Returns the content of a file for `engine`.
    pub fn write(&self, engine: Engine, encoding: Encoding) -> Vec<u8> {
        let mut writer = create(MAP_HEADER, engine, encoding);
        Value::write(self, &mut writer);
        writer.out
    }

    /// The same XML as `lcf2xml` prints.
    pub fn to_xml(&self, engine: Engine) -> String {
        to_xml("LMU", self, engine)
    }

    /// To be called before a changed map is written.
    pub fn prepare_save(&mut self) {
        self.save_count = self.save_count.wrapping_add(1);
    }
}

/// The map tree (`RPG_RT.lmt`).
impl TreeMap {
    /// Reads the content of a file. Texts are in `encoding`.
    pub fn read(data: &[u8], encoding: Encoding) -> Result<Self> {
        let mut reader = open(
            data,
            encoding,
            MAP_TREE_HEADER,
            "This is not a valid RPG2000 map tree.",
        )?;
        let mut tree = Self::default();
        tree.read(&mut reader, 0)?;
        Ok(tree)
    }

    /// Returns the content of a file for `engine`.
    pub fn write(&self, engine: Engine, encoding: Encoding) -> Vec<u8> {
        let mut writer = create(MAP_TREE_HEADER, engine, encoding);
        Value::write(self, &mut writer);
        writer.out
    }

    /// The same XML as `lcf2xml` prints.
    pub fn to_xml(&self, engine: Engine) -> String {
        to_xml("LMT", self, engine)
    }
}

/// The database (`RPG_RT.ldb`).
impl Database {
    /// The database itself says which engine it is for.
    pub fn engine(&self) -> Engine {
        if self.system.ldb_id == 2003 {
            Engine::Rm2k3
        } else {
            Engine::Rm2k
        }
    }

    /// Reads the content of a file and sets up the actors. Texts are in `encoding`.
    pub fn read(data: &[u8], encoding: Encoding) -> Result<Self> {
        let mut reader = open(
            data,
            encoding,
            DATABASE_HEADER,
            "This is not a valid RPG2000 database.",
        )?;
        let mut database = Self::default();
        database.read(&mut reader, 0)?;
        let engine = database.engine();
        for actor in &mut database.actors {
            actor.setup(engine);
        }
        Ok(database)
    }

    /// Returns the content of a file for [`Database::engine`].
    pub fn write(&self, encoding: Encoding) -> Vec<u8> {
        let mut writer = create(DATABASE_HEADER, self.engine(), encoding);
        // An end mark would be too much for RPG_RT.
        write_fields(self, &Self::default(), &mut writer);
        writer.out
    }

    /// The same XML as `lcf2xml` prints.
    pub fn to_xml(&self) -> String {
        to_xml("LDB", self, self.engine())
    }

    /// Gives `act` each text for the player in the entries of all lists, in the terms and in the
    /// system, with the name of the list and of the field: "actors" and "name". Texts in the
    /// structures of an entry are left out, among them the commands of events.
    pub fn each_text(&mut self, act: &mut dyn FnMut(&'static str, &'static str, &mut String)) {
        // Some lists have a second code that stands for nothing, see `EMPTY`
        let lists = self.fields().iter().filter(|field| !field.is_empty());
        for list in lists {
            self.field_mut(list.code).each_record(&mut |entry| {
                each_text(entry, &mut |field, text| act(list.name, field, text));
            });
        }
    }

    /// To be called before a changed database is written.
    pub fn prepare_save(&mut self) {
        self.system.save_count = self.system.save_count.wrapping_add(1);
    }
}

/// Saved games (`SaveNN.lsd`).
impl Save {
    /// Reads the content of a file. Texts are in the encoding that the file names, or else in
    /// `encoding`.
    pub fn read(data: &[u8], encoding: Encoding) -> Result<Self> {
        let mut reader = open(
            data,
            encoding,
            SAVE_HEADER,
            "This is not a valid RPG2000 save.",
        )?;
        let start = reader.tell();
        let mut save = Self::default();
        save.read(&mut reader, 0)?;
        if let Some(encoding) = save.encoding()? {
            let mut reader = Reader::new(data, encoding);
            reader.seek(start.into())?;
            save = Self::default();
            save.read(&mut reader, 0)?;
        }
        Ok(save)
    }

    /// Returns the content of a file for `engine`. The encoding is chosen as in [`Save::read`].
    pub fn write(&self, engine: Engine, encoding: Encoding) -> Result<Vec<u8>> {
        let encoding = self.encoding()?.unwrap_or(encoding);
        let mut writer = create(SAVE_HEADER, engine, encoding);
        // An end mark would be too much for RPG_RT.
        write_fields(self, &Self::default(), &mut writer);
        Ok(writer.out)
    }

    /// The same XML as `lcf2xml` prints.
    pub fn to_xml(&self, engine: Engine) -> String {
        to_xml("LSD", self, engine)
    }

    fn encoding(&self) -> Result<Option<Encoding>> {
        let code_page = self.easyrpg_data.codepage;
        if code_page <= 0 {
            return Ok(None);
        }
        Encoding::for_name(&code_page.to_string())
            .map(Some)
            .ok_or(Error("The code page of the save file is not known"))
    }

    /// To be called before a game is saved. `time` is in seconds since 1970.
    pub fn prepare_save(&mut self, version: i32, codepage: i32, time: i64) {
        self.system.save_count = self.system.save_count.wrapping_add(1);
        self.title.timestamp = to_date_time(time);
        self.easyrpg_data.version = version;
        self.easyrpg_data.codepage = codepage;
    }
}

/// Days from 1899-12-30 to 1970-01-01.
const UNIX_DATE_DELTA: f64 = 25569.0;
const SECONDS_PER_DAY: f64 = 86400.0;

/// Converts seconds since 1970 to days since 1899-12-30, as in [`SaveTitle::timestamp`].
pub fn to_date_time(time: i64) -> f64 {
    time as f64 / SECONDS_PER_DAY + UNIX_DATE_DELTA
}

/// Converts days since 1899-12-30 to seconds since 1970.
pub fn to_unix_time(date_time: f64) -> i64 {
    // Not simplified, so that the result is rounded like in the original.
    (date_time * SECONDS_PER_DAY - UNIX_DATE_DELTA * SECONDS_PER_DAY + 0.5) as i64
}

impl Actor {
    /// Fills the values that depend on the engine when a file does not have them.
    pub fn setup(&mut self, engine: Engine) {
        let (max_final_level, exp) = match engine {
            Engine::Rm2k => (50, 30),
            Engine::Rm2k3 => (99, 300),
        };
        for (value, default) in [
            (&mut self.final_level, max_final_level),
            (&mut self.exp_base, exp),
            (&mut self.exp_inflation, exp),
        ] {
            if *value == -1 {
                *value = default;
            }
        }
        self.parameters.setup(max_final_level);
    }
}

impl Terms {
    /// The text to show for a term: `default` when the database does not have it.
    pub fn term_or_default<'a>(term: &'a str, default: &'a str) -> &'a str {
        if term == Self::DEFAULT_TERM {
            default
        } else {
            term
        }
    }
}

/// The element with an ID that counts from 1, `None` when there is no such element.
pub fn element<T>(list: &[T], id: i32) -> Option<&T> {
    list.get(usize::try_from(id).ok()?.checked_sub(1)?)
}

/// The names of all structures, for the comparison with the original.
pub(crate) fn struct_names() -> impl Iterator<Item = &'static str> {
    STRUCTS.iter().map(|(name, _)| *name)
}

/// A structure with its default values as XML.
pub(crate) fn default_struct_xml(name: &str, engine: Engine) -> Option<String> {
    let (_, create) = STRUCTS.iter().find(|(known, _)| *known == name)?;
    Some(struct_xml(&*create(), engine))
}

pub(crate) fn struct_xml(value: &dyn Value, engine: Engine) -> String {
    let mut xml = XmlWriter::new(engine);
    value.write_xml(&mut xml);
    xml.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn latin() -> Encoding {
        Encoding::for_name("1252").unwrap()
    }

    fn map() -> Map {
        let page = EventPage {
            id: 1,
            character_name: "Hero\u{e4}".to_owned(),
            move_route: MoveRoute {
                move_commands: vec![MoveCommand {
                    command_id: MoveCommand::PLAY_SOUND_EFFECT,
                    parameter_string: "Beep".to_owned(),
                    parameter_a: 300,
                    ..MoveCommand::default()
                }],
                ..MoveRoute::default()
            },
            event_commands: vec![EventCommand {
                code: EventCommand::SHOW_MESSAGE,
                string: "Hello".to_owned(),
                parameters: vec![1, -1],
                ..EventCommand::default()
            }],
            ..EventPage::default()
        };
        Map {
            width: 25,
            lower_layer: vec![5000, -1],
            events: vec![Event {
                id: 7,
                pages: vec![page],
                ..Event::default()
            }],
            ..Map::default()
        }
    }

    fn save() -> Save {
        let mut save = Save::default();
        save.system.switches = vec![true, false, true];
        save.system.variables = vec![1, -5];
        save.system.maniac_strings = vec![String::new(), String::new(), "third".to_owned()];
        save.party_location.base.position_x = 9;
        save.pictures = vec![SavePicture {
            id: 3,
            name: "p".to_owned(),
            current_x: 1.5,
            ..SavePicture::default()
        }];
        save
    }

    #[test]
    fn a_file_is_read_as_it_was_written() {
        let map = map();
        let data = map.write(Engine::Rm2k3, latin());
        assert_eq!(data[..14], *b"\x0aLcfMapUnit\x02\x01\x19");
        assert_eq!(Map::read(&data, latin()), Ok(map));

        let save = save();
        let data = save.write(Engine::Rm2k3, latin()).unwrap();
        assert_eq!(Save::read(&data, latin()), Ok(save));

        let tree = TreeMap {
            maps: vec![MapInfo::default(), MapInfo::default()],
            tree_order: vec![0, 2, 1],
            active_node: 1,
            ..TreeMap::default()
        };
        let data = tree.write(Engine::Rm2k, latin());
        assert_eq!(TreeMap::read(&data, latin()), Ok(tree));
    }

    #[test]
    fn many_string_variables_with_gaps_are_not_too_much() {
        let mut save = Save::default();
        save.system.maniac_strings = vec!["text".to_owned(); 20_000];
        for text in save.system.maniac_strings.iter_mut().step_by(2) {
            text.clear();
        }
        let data = save.write(Engine::Rm2k3, latin()).unwrap();
        assert_eq!(Save::read(&data, latin()), Ok(save));
    }

    #[test]
    fn other_files_are_refused() {
        assert!(Map::read(b"\x0bLcfDataBase", latin()).is_err());
        assert!(Map::read(b"", latin()).is_err());
        // Only the length is checked.
        assert_eq!(Map::read(b"\x0aLcfMapTree", latin()), Ok(Map::default()));
    }

    #[test]
    fn unknown_fields_are_skipped() {
        let data = b"\x0aLcfMapUnit\x81\x7f\x03abc\x02\x01\x1e\x00";
        assert_eq!(Map::read(data, latin()).unwrap().width, 30);
    }

    #[test]
    fn values_depend_on_the_engine() {
        let mut database = Database::default();
        database.actors.push(Actor::default());
        let data = database.write(latin());
        let read = Database::read(&data, latin()).unwrap();
        assert_eq!(read.engine(), Engine::Rm2k);
        assert_eq!(
            (read.actors[0].final_level, read.actors[0].exp_base),
            (50, 30)
        );
        assert_eq!(read.actors[0].parameters.maxsp, [0; 50]);
        // Now with six curves, but without the three values.
        let size = data.len() + 2 + 6 * 100 - 3 * 7;
        assert_eq!(read.write(latin()).len(), size);

        database.system.ldb_id = 2003;
        let read = Database::read(&database.write(latin()), latin()).unwrap();
        assert_eq!(
            (read.actors[0].final_level, read.actors[0].exp_base),
            (99, 300)
        );
    }

    #[test]
    fn flags_of_the_other_engine_are_left_out() {
        let page = TroopPageCondition::default();
        assert!(!struct_xml(&page, Engine::Rm2k).contains("<turn_enemy>"));
        assert!(struct_xml(&page, Engine::Rm2k3).contains("<turn_enemy>F</turn_enemy>"));
    }

    #[test]
    fn the_code_page_in_a_save_file_is_used() {
        let mut save = save();
        save.title.hero_name = "\u{ac00}".to_owned();
        save.easyrpg_data.codepage = 949;
        let data = save.write(Engine::Rm2k3, latin()).unwrap();
        assert_eq!(Save::read(&data, latin()), Ok(save.clone()));
        save.easyrpg_data.codepage = 99999;
        assert!(save.write(Engine::Rm2k3, latin()).is_err());
    }

    #[test]
    fn damaged_files_are_an_end() {
        let files = [
            map().write(Engine::Rm2k3, latin()),
            save().write(Engine::Rm2k3, latin()).unwrap(),
        ];
        let mut random = 1u32;
        let mut next = |limit: usize| {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (random >> 8) as usize % limit
        };
        for round in 0..4000 {
            let mut data = files[round % 2].clone();
            for _ in 0..=next(3) {
                let at = 12 + next(data.len() - 12);
                data[at] = next(256) as u8;
            }
            data.truncate(data.len() - next(2) * next(data.len() - 12));
            let _ = Map::read(&data, latin());
            let _ = Save::read(&data, latin());
        }
    }

    #[test]
    fn commands_without_an_end_are_refused() {
        let mut data = map().write(Engine::Rm2k3, latin());
        let text = data.windows(5).position(|part| part == b"Hello").unwrap();
        data.truncate(text + 5);
        assert!(Map::read(&data, latin()).is_err());
    }

    #[test]
    fn time_as_in_the_tests_of_liblcf() {
        for (time, date_time) in [
            (164_157_300, 27468.96875),
            (973_479_600, 36836.125),
            (926_726_400, 36295.0),
            (921_364_200, 36232.9375),
        ] {
            assert_eq!(to_date_time(time), date_time);
            assert_eq!(to_unix_time(date_time), time);
        }
    }

    #[test]
    fn elements_count_from_1() {
        assert_eq!(element(&["a", "b"], 2), Some(&"b"));
        assert_eq!(element(&["a", "b"], 3), None);
        assert_eq!(element(&["a", "b"], 0), None);
        assert_eq!(element(&["a", "b"], -1), None);
    }
}
