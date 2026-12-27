//! Reading and writing of structures by the tables in `generated.rs` (`reader_struct.h` and
//! `reader_flags.cpp` of liblcf).

use super::reader::Reader;
use super::writer::Writer;
use super::xml::XmlWriter;
use super::{Engine, Error, Result};

/// The field is written even when it has its default value.
pub(crate) const ALWAYS: u8 = 1 << 0;
/// The same, but only for RPG Maker 2000.
pub(crate) const ALWAYS_IN_2K: u8 = 1 << 1;
/// The field is not written for RPG Maker 2000.
pub(crate) const RM2K3: u8 = 1 << 2;
/// The number of bytes of a field that follows.
pub(crate) const SIZE: u8 = 1 << 3;
/// The number of items of a field that follows.
pub(crate) const COUNT: u8 = 1 << 4;
/// A field without content.
pub(crate) const EMPTY: u8 = 1 << 5;
/// The version of the database: always in a file for RPG Maker 2003, without content when 0.
pub(crate) const VERSION: u8 = 1 << 6;
/// See `Reader::in_place`.
pub(crate) const IN_PLACE: u8 = 1 << 7;

/// One row in the table of a structure.
pub(crate) struct Field {
    pub code: i32,
    pub name: &'static str,
    pub marks: u8,
}

impl Field {
    /// `path` is the Rust code of the field, such as `base.active` or `r#type`.
    pub const fn new(code: i32, path: &'static str, marks: u8) -> Self {
        let bytes = path.as_bytes();
        let mut start = bytes.len();
        while start > 0 && !matches!(bytes[start - 1], b'.' | b'#' | b' ') {
            start -= 1;
        }
        Self {
            code,
            name: path.split_at(start).1,
            marks,
        }
    }

    fn is(&self, mark: u8) -> bool {
        self.marks & mark != 0
    }

    pub fn is_empty(&self) -> bool {
        self.is(EMPTY)
    }
}

/// Anything that a file has as the content of a field.
pub(crate) trait Value: std::any::Any {
    /// Reads `length` bytes, or what the original reads instead of them.
    fn read(&mut self, reader: &mut Reader, length: u32) -> Result<()>;
    fn write(&self, writer: &mut Writer);
    fn write_xml(&self, xml: &mut XmlWriter);
    fn equals(&self, other: &dyn Value) -> bool;
    /// The number of items of a list.
    fn count(&self) -> usize {
        0
    }
    /// Gives `act` the structure that this is, or each one that is in this list.
    fn each_record(&mut self, _act: &mut dyn FnMut(&mut dyn Record)) {}
}

/// Makes a value of some type.
pub(crate) type Create = fn() -> Box<dyn Value>;

/// The part of [`Value`] that is the same for all types.
macro_rules! equals {
    () => {
        fn equals(&self, other: &dyn Value) -> bool {
            (other as &dyn std::any::Any).downcast_ref() == Some(self)
        }
    };
}
pub(crate) use equals;

/// A structure with a table.
pub(crate) trait Record: Value {
    fn name(&self) -> &'static str;
    fn fields(&self) -> &'static [Field];
    /// The field with a code from the table.
    fn field(&self, code: i32) -> &dyn Value;
    fn field_mut(&mut self, code: i32) -> &mut dyn Value;
    fn id(&self) -> Option<i32> {
        None
    }
    fn read_id(&mut self, _reader: &mut Reader) {}
    /// The values that are not written to a file for this engine.
    fn default_for(_engine: Engine) -> Self
    where
        Self: Default,
    {
        Self::default()
    }
}

/// Gives `act` the texts of a structure with the names of their fields, but not those of the
/// structures in it. Texts that are [`IN_PLACE`], as the names of music, are no text for a
/// player: `ForEachString` of liblcf leaves them out too.
pub(crate) fn each_text(record: &mut dyn Record, act: &mut dyn FnMut(&'static str, &mut String)) {
    for field in record.fields() {
        if field.is(IN_PLACE | SIZE | COUNT | EMPTY) {
            continue;
        }
        let value: &mut dyn std::any::Any = record.field_mut(field.code);
        if let Some(text) = value.downcast_mut() {
            act(field.name, text);
        }
    }
}

/// Implements [`Record`]. Options: `id` when it has an `id`, `setup` when its default values
/// depend on the engine. Rows: code, field, marks.
macro_rules! record {
    ($type:ident $(, $option:ident)*, {
        $($code:literal $($path:ident).+ $($mark:ident)*,)*
    }) => {
        impl Record for $type {
            fn name(&self) -> &'static str {
                stringify!($type)
            }
            fn fields(&self) -> &'static [Field] {
                const FIELDS: &[Field] =
                    &[$(Field::new($code, stringify!($($path).+), 0 $(| $mark)*)),*];
                FIELDS
            }
            fn field(&self, code: i32) -> &dyn Value {
                match code {
                    $($code => &self.$($path).+,)*
                    _ => unreachable!("not in the table"),
                }
            }
            fn field_mut(&mut self, code: i32) -> &mut dyn Value {
                match code {
                    $($code => &mut self.$($path).+,)*
                    _ => unreachable!("not in the table"),
                }
            }
            $(record!(@$option);)*
        }
    };
    (@id) => {
        fn id(&self) -> Option<i32> {
            Some(self.id)
        }
        fn read_id(&mut self, reader: &mut crate::lcf::reader::Reader) {
            self.id = reader.int();
        }
    };
    (@setup) => {
        fn default_for(engine: crate::lcf::Engine) -> Self {
            let mut value = Self::default();
            value.setup(engine);
            value
        }
    };
}
pub(crate) use record;

fn read_record(record: &mut dyn Record, reader: &mut Reader) -> Result<()> {
    while !reader.eof() {
        let code = reader.int();
        if code == 0 {
            break;
        }
        let length = reader.int() as u32;
        let Some(field) = record.fields().iter().find(|field| field.code == code) else {
            reader.skip(length);
            continue;
        };
        let start = reader.tell();
        if field.is(SIZE | COUNT) {
            0i32.read(reader, length)?;
        } else if !field.is(EMPTY) {
            reader.in_place = field.is(IN_PLACE);
            record.field_mut(code).read(reader, length)?;
        }
        let bytes_read = reader.tell().wrapping_sub(start);
        if bytes_read != length {
            reader.seek(start.into())?;
            reader.skip(bytes_read);
            reader.seek(start.wrapping_add(length).into())?;
        }
    }
    Ok(())
}

/// Writes the fields that differ from `default`, without the end mark.
pub(crate) fn write_fields(record: &dyn Record, default: &dyn Record, writer: &mut Writer) {
    let is_2k3 = writer.engine == Engine::Rm2k3;
    for field in record.fields() {
        if field.is(RM2K3) && !is_2k3 {
            continue;
        }
        let value = record.field(field.code);
        let default = default.field(field.code);
        let always = field.is(if is_2k3 {
            ALWAYS | VERSION
        } else {
            ALWAYS | ALWAYS_IN_2K
        });
        let unchanged = if field.is(SIZE | COUNT) {
            value.count() == default.count()
        } else {
            value.equals(default)
        };
        if unchanged && !always {
            continue;
        }
        writer.int(field.code);
        writer.sized(|writer| {
            if field.is(COUNT) {
                writer.int(value.count() as i32);
            } else if field.is(SIZE) {
                writer.size_of(|writer| value.write(writer));
            } else if !(field.is(EMPTY) || field.is(VERSION) && value.equals(&0i32)) {
                value.write(writer);
            }
        });
    }
}

fn write_record_xml(record: &dyn Record, xml: &mut XmlWriter) {
    xml.element(record.name(), record.id(), |xml| {
        for field in record.fields() {
            if !field.is(SIZE | COUNT | EMPTY) {
                let value = record.field(field.code);
                xml.element(field.name, None, |xml| value.write_xml(xml));
            }
        }
    });
}

impl<T: Record + Default + PartialEq> Value for T {
    fn read(&mut self, reader: &mut Reader, _length: u32) -> Result<()> {
        read_record(self, reader)
    }
    fn write(&self, writer: &mut Writer) {
        write_fields(self, &T::default_for(writer.engine), writer);
        writer.int(0);
    }
    fn write_xml(&self, xml: &mut XmlWriter) {
        write_record_xml(self, xml);
    }
    fn each_record(&mut self, act: &mut dyn FnMut(&mut dyn Record)) {
        act(self);
    }
    equals!();
}

impl<T: Record + Default + Clone + PartialEq> Value for Vec<T> {
    fn read(&mut self, reader: &mut Reader, _length: u32) -> Result<()> {
        let count = usize::try_from(reader.int())
            .map_err(|_| Error("The file is damaged: negative count"))?;
        reader.charge(count as u64 * size_of::<T>() as u64)?;
        // A second list in the same place changes the items of the first one.
        self.resize(count, T::default());
        for item in self {
            item.read_id(reader);
            read_record(item, reader)?;
        }
        Ok(())
    }
    fn write(&self, writer: &mut Writer) {
        let default = T::default_for(writer.engine);
        writer.int(self.len() as i32);
        for item in self {
            if let Some(id) = item.id() {
                writer.int(id);
            }
            write_fields(item, &default, writer);
            writer.int(0);
        }
    }
    fn write_xml(&self, xml: &mut XmlWriter) {
        for item in self {
            write_record_xml(item, xml);
        }
    }
    fn each_record(&mut self, act: &mut dyn FnMut(&mut dyn Record)) {
        for item in self {
            act(item);
        }
    }
    equals!();
}

/// One of a set of flags.
pub(crate) struct Flag<T> {
    pub name: &'static str,
    /// The flag is not written for RPG Maker 2000.
    pub rm2k3: bool,
    pub get: fn(&T) -> bool,
    pub set: fn(&mut T, bool),
}

/// Flags that a file has as bits.
pub(crate) trait FlagSet: Sized + 'static {
    const NAME: &'static str;
    const FLAGS: &'static [Flag<Self>];

    fn read_flags(&mut self, reader: &mut Reader, length: u32) {
        let mut byte = [0];
        for (index, flags) in Self::FLAGS.chunks(8).enumerate() {
            // The first byte is read even when there is none.
            if index > 0 && index as i32 >= length as i32 {
                break;
            }
            reader.bytes(&mut byte);
            for (bit, flag) in flags.iter().enumerate() {
                (flag.set)(self, byte[0] >> bit & 1 != 0);
            }
        }
    }

    /// The flags that are in a file for this engine.
    fn flags_of(engine: Engine) -> impl Iterator<Item = &'static Flag<Self>> {
        Self::FLAGS
            .iter()
            .filter(move |flag| !flag.rm2k3 || engine == Engine::Rm2k3)
    }

    fn write_flags(&self, writer: &mut Writer) {
        // The bits have no gaps for the flags that are left out. The original reads such a
        // file differently.
        for (index, flag) in Self::flags_of(writer.engine).enumerate() {
            if index % 8 == 0 {
                writer.out.push(0);
            }
            if let Some(byte) = writer.out.last_mut() {
                *byte |= u8::from((flag.get)(self)) << (index % 8);
            }
        }
    }

    fn write_flags_xml(&self, xml: &mut XmlWriter) {
        xml.element(Self::NAME, None, |xml| {
            for flag in Self::flags_of(xml.engine) {
                xml.element(flag.name, None, |xml| xml.flag((flag.get)(self)));
            }
        });
    }
}

/// Implements [`FlagSet`]. Rows: flag, `RM2K3` when only that engine has it.
macro_rules! flags {
    ($type:ident, $name:literal, { $($flag:ident $($rm2k3:ident)?,)* }) => {
        impl FlagSet for $type {
            const NAME: &'static str = $name;
            const FLAGS: &'static [Flag<Self>] = &[$(Flag {
                name: stringify!($flag),
                rm2k3: 0 $(| $rm2k3)? != 0,
                get: |flags| flags.$flag,
                set: |flags, value| flags.$flag = value,
            }),*];
        }

        impl Value for $type {
            fn read(
                &mut self,
                reader: &mut crate::lcf::reader::Reader,
                length: u32,
            ) -> crate::lcf::Result<()> {
                self.read_flags(reader, length);
                Ok(())
            }
            fn write(&self, writer: &mut crate::lcf::writer::Writer) {
                self.write_flags(writer);
            }
            fn write_xml(&self, xml: &mut crate::lcf::xml::XmlWriter) {
                self.write_flags_xml(xml);
            }
            crate::lcf::record::equals!();
        }
    };
}
pub(crate) use flags;

impl Value for bool {
    fn read(&mut self, reader: &mut Reader, length: u32) -> Result<()> {
        *self = reader.int() > 0;
        go_to_end(reader, length, 1)
    }
    fn write(&self, writer: &mut Writer) {
        writer.out.push(u8::from(*self));
    }
    fn write_xml(&self, xml: &mut XmlWriter) {
        xml.flag(*self);
    }
    equals!();
}

impl Value for i32 {
    fn read(&mut self, reader: &mut Reader, length: u32) -> Result<()> {
        *self = 0;
        match length {
            0 => {}
            1..=5 => *self = reader.int(),
            _ => reader.seek_by(length.into())?,
        }
        Ok(())
    }
    fn write(&self, writer: &mut Writer) {
        writer.int(*self);
    }
    fn write_xml(&self, xml: &mut XmlWriter) {
        xml.value(self);
    }
    equals!();
}

/// Corrects the position after a value of a fixed size, as the original does it.
fn go_to_end(reader: &mut Reader, length: u32, size: u32) -> Result<()> {
    let difference = length.wrapping_sub(size) as i32;
    if difference != 0 {
        reader.seek_by(difference.into())?;
    }
    Ok(())
}

macro_rules! fixed_size {
    ($($type:ident $write:ident),*) => {$(
        impl Value for $type {
            fn read(&mut self, reader: &mut Reader, length: u32) -> Result<()> {
                let mut bytes = self.to_le_bytes();
                reader.bytes(&mut bytes);
                *self = Self::from_le_bytes(bytes);
                go_to_end(reader, length, size_of::<Self>() as u32)
            }
            fn write(&self, writer: &mut Writer) {
                writer.out.extend_from_slice(&self.to_le_bytes());
            }
            fn write_xml(&self, xml: &mut XmlWriter) {
                xml.$write(*self);
            }
            equals!();
        }
    )*};
}
fixed_size!(i8 value, u8 value, i16 value, u32 value, f64 float);

impl Value for String {
    fn read(&mut self, reader: &mut Reader, length: u32) -> Result<()> {
        *self = if reader.in_place {
            let mut old = std::mem::take(self).into_bytes();
            reader.text_over(&mut old, length.into())?
        } else {
            reader.text(length.into())?
        };
        Ok(())
    }
    fn write(&self, writer: &mut Writer) {
        writer.text(self);
    }
    fn write_xml(&self, xml: &mut XmlWriter) {
        xml.text(self);
    }
    equals!();
}

impl Value for Vec<bool> {
    fn read(&mut self, reader: &mut Reader, length: u32) -> Result<()> {
        *self = reader.items(length, |[byte]| byte > 0)?;
        Ok(())
    }
    fn write(&self, writer: &mut Writer) {
        writer.out.extend(self.iter().map(|&item| u8::from(item)));
    }
    fn write_xml(&self, xml: &mut XmlWriter) {
        xml.list(self, |xml, &item| xml.flag(item));
    }
    equals!();
    fn count(&self) -> usize {
        self.len()
    }
}

macro_rules! number_list {
    ($($type:ident),*) => {$(
        impl Value for Vec<$type> {
            fn read(&mut self, reader: &mut Reader, length: u32) -> Result<()> {
                let size = size_of::<$type>() as u32;
                *self = reader.items(length / size, $type::from_le_bytes)?;
                let rest = length % size;
                if rest > 0 {
                    reader.seek_by(rest.into())?;
                    self.push(0);
                }
                Ok(())
            }
            fn write(&self, writer: &mut Writer) {
                writer.out.extend(self.iter().flat_map(|item| item.to_le_bytes()));
            }
            fn write_xml(&self, xml: &mut XmlWriter) {
                xml.list(self, |xml, item| xml.value(item));
            }
            equals!();
            fn count(&self) -> usize {
                self.len()
            }
        }
    )*};
}
number_list!(u8, i16, i32, u32);
