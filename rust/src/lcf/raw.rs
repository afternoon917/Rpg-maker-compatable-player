//! The structures that have a form of their own in the files (`ldb_eventcommand.cpp`,
//! `ldb_parameters.cpp`, `ldb_equipment.cpp`, `lmu_movecommand.cpp`, `lmt_treemap.cpp`,
//! `lmt_rect.cpp` and `dbstring_struct.cpp` of liblcf).

use super::reader::Reader;
use super::record::{Value, equals};
use super::writer::Writer;
use super::xml::XmlWriter;
use super::{Equipment, Error, EventCommand, MoveCommand, Parameters, Rect, Result, TreeMap};

/// The original never ends then, or not before all memory is used.
const ENDLESS: Error = Error("The file is damaged: a list has no end");

/// Writes an element for every field of `$self` that is named.
macro_rules! elements {
    ($self:ident, $xml:ident, $($field:ident)*) => {{
        $($xml.element(stringify!($field), None, |xml| $self.$field.write_xml(xml));)*
    }};
}

impl Parameters {
    /// Fills the curves up to a level.
    pub fn setup(&mut self, final_level: i32) {
        let level = usize::try_from(final_level).unwrap_or(0);
        for (curve, value) in [
            (&mut self.maxhp, 1),
            (&mut self.maxsp, 0),
            (&mut self.attack, 1),
            (&mut self.defense, 1),
            (&mut self.spirit, 1),
            (&mut self.agility, 1),
        ] {
            if curve.len() < level {
                curve.resize(level, value);
            }
        }
    }
}

impl Value for Parameters {
    fn read(&mut self, reader: &mut Reader, length: u32) -> Result<()> {
        self.maxhp.read(reader, length / 6)?;
        self.maxsp.read(reader, length / 6)?;
        self.attack.read(reader, length / 6)?;
        self.defense.read(reader, length / 6)?;
        self.spirit.read(reader, length / 6)?;
        self.agility.read(reader, length / 6)
    }
    fn write(&self, writer: &mut Writer) {
        self.maxhp.write(writer);
        self.maxsp.write(writer);
        self.attack.write(writer);
        self.defense.write(writer);
        self.spirit.write(writer);
        self.agility.write(writer);
    }
    fn write_xml(&self, xml: &mut XmlWriter) {
        xml.element("Parameters", None, |xml| {
            elements!(self, xml, maxhp maxsp attack defense spirit agility);
        });
    }
    equals!();
}

impl Value for Equipment {
    fn read(&mut self, reader: &mut Reader, length: u32) -> Result<()> {
        if length != 10 {
            reader.skip(length);
            return Ok(());
        }
        self.weapon_id.read(reader, 2)?;
        self.shield_id.read(reader, 2)?;
        self.armor_id.read(reader, 2)?;
        self.helmet_id.read(reader, 2)?;
        self.accessory_id.read(reader, 2)
    }
    fn write(&self, writer: &mut Writer) {
        self.weapon_id.write(writer);
        self.shield_id.write(writer);
        self.armor_id.write(writer);
        self.helmet_id.write(writer);
        self.accessory_id.write(writer);
    }
    fn write_xml(&self, xml: &mut XmlWriter) {
        xml.element("Equipment", None, |xml| {
            elements!(self, xml, weapon_id shield_id armor_id helmet_id accessory_id);
        });
    }
    equals!();
}

impl Value for Rect {
    fn read(&mut self, reader: &mut Reader, _length: u32) -> Result<()> {
        self.l.read(reader, 4)?;
        self.t.read(reader, 4)?;
        self.r.read(reader, 4)?;
        self.b.read(reader, 4)
    }
    fn write(&self, writer: &mut Writer) {
        self.l.write(writer);
        self.t.write(writer);
        self.r.write(writer);
        self.b.write(writer);
    }
    fn write_xml(&self, xml: &mut XmlWriter) {
        xml.element("Rect", None, |xml| {
            for (name, value) in [("l", self.l), ("t", self.t), ("r", self.r), ("b", self.b)] {
                // The original prints them as signed numbers.
                xml.element(name, None, |xml| xml.value(value as i32));
            }
        });
    }
    equals!();
}

fn read_text(reader: &mut Reader) -> Result<String> {
    let size = reader.int();
    reader.text(size.into())
}

/// Reads a count and as many numbers.
fn read_numbers(reader: &mut Reader) -> Result<Vec<i32>> {
    let count = reader.int().max(0);
    reader.charge(count as u64 * size_of::<i32>() as u64)?;
    Ok((0..count).map(|_| reader.int()).collect())
}

fn write_numbers(numbers: &[i32], writer: &mut Writer) {
    writer.int(numbers.len() as i32);
    for &number in numbers {
        writer.int(number);
    }
}

impl Value for EventCommand {
    fn read(&mut self, reader: &mut Reader, _length: u32) -> Result<()> {
        self.code = reader.int();
        if self.code != 0 {
            self.indent = reader.int();
            self.string = read_text(reader)?;
            self.parameters = read_numbers(reader)?;
        }
        Ok(())
    }
    fn write(&self, writer: &mut Writer) {
        writer.int(self.code);
        writer.int(self.indent);
        writer.sized(|writer| writer.text(&self.string));
        write_numbers(&self.parameters, writer);
    }
    fn write_xml(&self, xml: &mut XmlWriter) {
        xml.element("EventCommand", None, |xml| {
            elements!(self, xml, code indent string parameters);
        });
    }
    equals!();
}

impl Value for Vec<EventCommand> {
    fn read(&mut self, reader: &mut Reader, length: u32) -> Result<()> {
        let end = u64::from(reader.tell()) + u64::from(length);
        // The end is marked with four zeros.
        while reader.peek() != 0 {
            if u64::from(reader.tell()) >= end {
                reader.seek(end)?;
                return skip_to_end_mark(reader);
            }
            if !reader.good() {
                return Err(ENDLESS);
            }
            reader.charge(size_of::<EventCommand>() as u64)?;
            let mut command = EventCommand::default();
            command.read(reader, 0)?;
            self.push(command);
        }
        reader.seek_by(4)
    }
    fn write(&self, writer: &mut Writer) {
        for command in self {
            command.write(writer);
        }
        writer.out.extend_from_slice(&[0; 4]);
    }
    fn write_xml(&self, xml: &mut XmlWriter) {
        for command in self {
            command.write_xml(xml);
        }
    }
    equals!();
    fn count(&self) -> usize {
        self.len()
    }
}

/// Goes behind the next four zeros, for commands that are longer than their size says.
fn skip_to_end_mark(reader: &mut Reader) -> Result<()> {
    let mut byte = [0xFF];
    loop {
        // At the end of the file the last byte counts again.
        let zeros = (0..4).take_while(|_| {
            reader.bytes(&mut byte);
            byte == [0]
        });
        if zeros.count() == 4 || reader.eof() {
            return Ok(());
        }
        if !reader.good() {
            return Err(ENDLESS);
        }
    }
}

impl Value for MoveCommand {
    fn read(&mut self, reader: &mut Reader, _length: u32) -> Result<()> {
        self.command_id = reader.int();
        match self.command_id {
            Self::SWITCH_ON | Self::SWITCH_OFF => self.parameter_a = reader.int(),
            Self::CHANGE_GRAPHIC => {
                self.parameter_string = read_text(reader)?;
                self.parameter_a = reader.int();
            }
            Self::PLAY_SOUND_EFFECT => {
                self.parameter_string = read_text(reader)?;
                self.parameter_a = reader.int();
                self.parameter_b = reader.int();
                self.parameter_c = reader.int();
            }
            _ => {}
        }
        Ok(())
    }
    fn write(&self, writer: &mut Writer) {
        writer.int(self.command_id);
        match self.command_id {
            Self::SWITCH_ON | Self::SWITCH_OFF => writer.int(self.parameter_a),
            Self::CHANGE_GRAPHIC => {
                writer.sized(|writer| writer.text(&self.parameter_string));
                writer.int(self.parameter_a);
            }
            Self::PLAY_SOUND_EFFECT => {
                writer.sized(|writer| writer.text(&self.parameter_string));
                writer.int(self.parameter_a);
                writer.int(self.parameter_b);
                writer.int(self.parameter_c);
            }
            _ => {}
        }
    }
    fn write_xml(&self, xml: &mut XmlWriter) {
        xml.element("MoveCommand", None, |xml| {
            elements!(self, xml, command_id);
            match self.command_id {
                Self::SWITCH_ON | Self::SWITCH_OFF => elements!(self, xml, parameter_a),
                Self::CHANGE_GRAPHIC => elements!(self, xml, parameter_string parameter_a),
                Self::PLAY_SOUND_EFFECT => {
                    elements!(self, xml, parameter_string parameter_a parameter_b parameter_c);
                }
                _ => {}
            }
        });
    }
    equals!();
}

impl Value for Vec<MoveCommand> {
    fn read(&mut self, reader: &mut Reader, length: u32) -> Result<()> {
        let end = u64::from(reader.tell()) + u64::from(length);
        while u64::from(reader.tell()) != end {
            if !reader.good() {
                return Err(ENDLESS);
            }
            reader.charge(size_of::<MoveCommand>() as u64)?;
            let mut command = MoveCommand::default();
            command.read(reader, 0)?;
            self.push(command);
        }
        Ok(())
    }
    fn write(&self, writer: &mut Writer) {
        for command in self {
            command.write(writer);
        }
    }
    fn write_xml(&self, xml: &mut XmlWriter) {
        for command in self {
            command.write_xml(xml);
        }
    }
    equals!();
    fn count(&self) -> usize {
        self.len()
    }
}

impl Value for TreeMap {
    fn read(&mut self, reader: &mut Reader, _length: u32) -> Result<()> {
        self.maps.read(reader, 0)?;
        self.tree_order = read_numbers(reader)?;
        self.active_node = reader.int();
        self.start.read(reader, 0)
    }
    fn write(&self, writer: &mut Writer) {
        self.maps.write(writer);
        write_numbers(&self.tree_order, writer);
        writer.int(self.active_node);
        self.start.write(writer);
    }
    fn write_xml(&self, xml: &mut XmlWriter) {
        xml.element("TreeMap", None, |xml| {
            elements!(self, xml, maps tree_order active_node start);
        });
    }
    equals!();
}

/// A size above this says how many empty texts follow in a list of texts.
const GAP: u64 = 0x8_0000_0000;

/// The string variables of the Maniac Patch.
impl Value for Vec<String> {
    fn read(&mut self, reader: &mut Reader, length: u32) -> Result<()> {
        // Counts on when there was a list before, but adds to that list.
        let mut index = 0u32;
        let end = reader.tell().wrapping_add(length);
        while reader.tell() < end {
            if !reader.good() {
                return Err(ENDLESS);
            }
            let size = reader.long_int();
            if size > u32::MAX.into() {
                index = index.wrapping_add(GAP.wrapping_sub(size) as u32);
                let count = usize::try_from(index as i32)
                    .map_err(|_| Error("The file is damaged: negative count"))?;
                let new = count.saturating_sub(self.len());
                reader.charge(new as u64 * size_of::<String>() as u64)?;
                self.resize(count, String::new());
            } else {
                reader.charge(size_of::<String>() as u64)?;
                let text = reader.text(size as i64)?;
                self.push(text);
                index = index.wrapping_add(1);
            }
        }
        if reader.tell() != end {
            reader.seek(end.into())?;
        }
        Ok(())
    }
    fn write(&self, writer: &mut Writer) {
        let mut gap = 0;
        for text in self {
            if text.is_empty() {
                gap += 1;
                continue;
            }
            if gap > 0 {
                writer.long_int(GAP - gap);
                gap = 0;
            }
            writer.sized(|writer| writer.text(text));
        }
    }
    fn write_xml(&self, xml: &mut XmlWriter) {
        for (text, id) in self.iter().zip(1..) {
            if !text.is_empty() {
                xml.element("item", Some(id), |xml| xml.text(text));
            }
        }
    }
    equals!();
}

#[cfg(test)]
mod tests {
    use super::super::Encoding;
    use super::*;

    #[test]
    fn event_commands_end_behind_four_zeros() {
        let end = |data: &[u8], length| {
            let mut reader = Reader::new(data, Encoding::for_name("1252").unwrap());
            let mut commands = Vec::<EventCommand>::new();
            commands.read(&mut reader, length).unwrap();
            assert_eq!(commands.len(), 1);
            reader.tell()
        };
        assert_eq!(end(&[10, 0, 0, 0, 0, 0, 0, 0, 7], 8), 8);
        // A size of 1: the end is searched from there.
        assert_eq!(end(&[10, 0, 0, 0, 10, 1, 0, 0, 0, 0, 7], 1), 10);
    }
}
