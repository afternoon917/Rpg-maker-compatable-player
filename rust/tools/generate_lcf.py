#!/usr/bin/env python3
"""Writes the data types of rust/src/lcf from the tables of liblcf.

  generate_lcf.py LIBLCF/generator/csv [OUTPUT]

OUTPUT is rust/src/lcf/generated.rs when it is left out. Needs rustfmt. The same
tables always give the same file.

Differences to liblcf's own generator (generator/generate.py):
- a derived structure holds its base structure in the field `base`
- the enums are integer constants, without the texts for their values
"""
import csv
import re
import subprocess
import sys
from collections import OrderedDict, namedtuple
from pathlib import Path

Struct = namedtuple("Struct", "name base has_id")
Field = namedtuple("Field", "name size type code default always is2k3 comment")

NUMBERS = {
    "Boolean": "bool", "Double": "f64", "UInt8": "u8", "UInt16": "u16", "UInt32": "u32",
    "Int8": "i8", "Int16": "i16", "Int32": "i32", "DatabaseVersion": "i32",
}
# Comments that say no more than the type does.
PLAIN_COMMENT = re.compile(
    r"(integer|string|flag|bool|int|double|chunks|array|\?|(char|short)\[\d*\]|(array - )?rpg::\w+"
    r"|array( x 6)? - (short|flag|uint32)|array of (rpg::\w+|short)|integer x 5)?( - rpg2003)?", re.I)
# liblcf fills these before it compares with the default values (StructDefault).
SET_UP_FOR_ENGINE = {"Actor"}
# Left out of a RPG Maker 2003 database when they are not changed (Field::isPresentIfDefault).
ALWAYS_IN_2K = {("Terms", 0x01), ("Terms", 0x03)}
KEYWORDS = {"type", "loop", "move", "match", "ref", "yield", "where", "use", "static", "in", "fn", "box"}


def rows(folder, *names):
    """All rows of the files, without the head lines, grouped by the first column."""
    result = OrderedDict()
    for name in names:
        with open(folder / name, newline="", encoding="utf-8") as file:
            for row in list(csv.reader(line for line in file if not line.startswith("#")))[1:]:
                result.setdefault(row[0], []).append(row[1:])
    return result


class Tables:
    """The content of the csv files, also used by reference/check_lcf.py."""

    def __init__(self, folder):
        self.structs = [Struct(name, base, has_id == "1" if has_id else None)
                        for group in rows(folder, "structs.csv", "structs_easyrpg.csv").values()
                        for name, base, has_id in group]
        self.fields = {name: [Field(f[0], f[1] == "t", f[2], int(f[3] or "0", 0), f[4], f[5] == "1", f[6] == "1", f[7])
                              for f in group]
                       for name, group in rows(folder, "fields.csv", "fields_easyrpg.csv").items()}
        self.flags = {name: [(flag, is2k3 == "1") for flag, is2k3 in group]
                      for name, group in rows(folder, "flags.csv", "flags_easyrpg.csv").items()}
        self.enums = {}
        for name, group in rows(folder, "enums.csv", "enums_easyrpg.csv").items():
            for enum, value, number in group:
                self.enums.setdefault(name, OrderedDict()).setdefault(enum, []).append((value, int(number, 0)))
        self.constants = rows(folder, "constants.csv")

    def flag_type(self, struct, field):
        """The name of a set of flags as it is in XML files."""
        name = field.type[:-len("_Flags")]
        return f"{struct}_Flags" if name == struct else f"{struct}_{field.type}"


def snake(name):
    """`ChangePBG` -> `CHANGE_PBG`"""
    name = re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", name.replace("EasyRpg", "Easyrpg"))
    return re.sub(r"([A-Z])([A-Z][a-z])", r"\1_\2", name).upper()


def ident(name):
    return f"r#{name}" if name in KEYWORDS else name


def rust_type(name):
    if name in NUMBERS:
        return NUMBERS[name]
    if name in ("String", "DBString"):
        return "String"
    if name == "DBBitArray":
        return "Vec<bool>"
    if name.endswith("_Flags"):
        return name.replace("_", "")
    if match := re.fullmatch(r"(Enum|Ref)<(.*)>", name):
        kind, inner = match.groups()
        return rust_type(inner.split(":")[1]) if kind == "Ref" and ":" in inner else "i32"
    if match := re.fullmatch(r"(Vector|DBArray)<(.*)>", name):
        return f"Vec<{rust_type(match[2])}>"
    if match := re.fullmatch(r"Array<(.*)>", name):
        return f"Vec<{rust_type(match[1].split(':')[0])}>"
    return name


def text(value):
    """A C++ string literal in Rust."""
    return re.sub(r"\\x([0-9a-fA-F])(?![0-9a-fA-F])", r"\\x0\1", value)


def default(field):
    """The Rust expression for the default value, None when it is the one of the type."""
    kind, value = rust_type(field.type), field.default
    if kind == "bool":
        return "true" if value == "True" else None
    if kind == "f64":
        return repr(float(value)) if float(value) else None
    if kind == "String":
        if match := re.fullmatch(r"(?:DBString\()?k(\w+?)\)?", value):
            return f"Self::{snake(match[1])}.to_owned()"
        return f"{text(value)}.to_owned()" if value else None
    if kind.startswith("Vec<"):
        if not value:
            return None
        items = eval(value, {"__builtins__": {}, "range": range})  # Python lists such as [1]*162
        if len(set(items)) == 1 and len(items) > 1:
            return f"vec![{items[0]}; {len(items)}]"
        if len(items) > 8 and items == list(range(items[0], items[0] + len(items))):
            return f"({items[0]}..{items[0] + len(items)}).collect()"
        return f"vec![{', '.join(map(str, items))}]"
    if kind in NUMBERS.values():
        if value.startswith("k"):
            return f"Self::{snake(value[1:])}"
        if "|" in value:  # depends on the engine, see Actor::setup
            return "-1"
        return str(int(value, 0)) if int(value, 0) else None
    if value and not field.type.endswith("_Flags"):  # such as Music{ "" }
        name = re.fullmatch(kind + r'\{ (".*") \}', value)[1]
        assert name == '""'
        return f"{kind} {{ name: String::new(), ..{kind}::default() }}"
    return None


def empty(kind):
    """The default value of a Rust type."""
    if kind == "bool":
        return "false"
    if kind == "f64":
        return "0.0"
    if kind in NUMBERS.values():
        return "0"
    if kind == "String":
        return "String::new()"
    if kind.startswith("Vec<"):
        return "Vec::new()"
    return f"{kind}::default()"


def write_struct(out, name, members):
    """members: name, type, default value or None, comment"""
    plain = all(value is None for _, _, value, _ in members)
    out.append(f"#[derive(Clone, Debug, PartialEq{', Default' if plain else ''})]")
    out.append(f"pub struct {name} {{")
    for member, kind, _, comment in members:
        if comment and not PLAIN_COMMENT.fullmatch(comment.strip()):
            out.append(f"/// {comment.strip()}")
        out.append(f"pub {member}: {kind},")
    out.append("}\n")
    if not plain:
        out.append(f"impl Default for {name} {{ fn default() -> Self {{ Self {{")
        for member, kind, value, _ in members:
            out.append(f"{member}: {value or empty(kind)},")
        out.append("} } }\n")


def generate(tables):
    out = ["// Written by rust/tools/generate_lcf.py from the tables of liblcf. Do not edit.",
           "// liblcf: Copyright (c) liblcf authors, MIT license, https://github.com/EasyRPG/liblcf\n",
           "use super::record::{ALWAYS, ALWAYS_IN_2K, COUNT, Create, EMPTY, Field, Flag, FlagSet, IN_PLACE, RM2K3, Record, SIZE, VERSION, Value,"
           "flags, record};\n"]
    for struct in tables.structs:
        fields = tables.fields[struct.name]
        constants = []
        for constant, kind, value, comment in tables.constants.get(struct.name, []):
            kind, value = ("&str", text(value)) if "char" in kind else ("i32", value)
            constants.append((snake(constant[1:]), f"/// {comment}\npub const {snake(constant[1:])}: {kind} = {value};"))
        for enum, values in tables.enums.get(struct.name, {}).items():
            # As in the original: `Item::Type_normal`, but `EventCommand::Code::Wait`.
            prefix = "" if enum == "Code" else snake(enum) + "_"
            for value, number in values:
                constants.append((prefix + snake(value), f"pub const {prefix}{snake(value)}: i32 = {number};"))
        names = [constant for constant, _ in constants]
        assert len(names) == len(set(names)), struct.name

        members = [("base", struct.base, None, "")] if struct.base else []
        members += [("id", "i32", None, "")] if struct.has_id else []
        members += [(ident(f.name), rust_type(f.type), default(f), f.comment)
                    for f in fields if not f.size and f.type != "EmptyBlock"]
        write_struct(out, struct.name, members)
        if constants:
            out += [f"impl {struct.name} {{", *(line for _, line in constants), "}\n"]
        for field in fields:
            if field.type.endswith("_Flags"):
                flags = tables.flags[field.type[:-len("_Flags")]]
                bits = int(field.default or "0")
                write_struct(out, rust_type(field.type),
                             [(flag, "bool", "true" if bits >> i & 1 else None, "") for i, (flag, _) in enumerate(flags)])
                out.append(f'flags!({rust_type(field.type)}, "{tables.flag_type(struct.name, field)}", {{')
                out += [f"    {flag}{' RM2K3' if is2k3 else ''}," for flag, is2k3 in flags]
                out.append("});\n")
        if struct.has_id is None:  # reading and writing is in raw.rs
            continue

        table = [(f"base.{ident(f.name)}", f) for f in tables.fields.get(struct.base, [])]
        table += [(ident(f.name), f) for f in fields]
        codes = [f.code for _, f in table]
        assert len(codes) == len(set(codes)) and 0 not in codes, struct.name
        options = ", id" if struct.has_id else ""
        options += ", setup" if struct.name in SET_UP_FOR_ENGINE else ""
        out.append(f"record!({struct.name}{options}, {{")
        for path, field in table:
            marks = []
            if field.type == "EmptyBlock":
                out.append(f"    // {field.name}: always without content, the field here is not used")
                path, marks = members[0][0], ["EMPTY"]
            if field.size:
                marks.append("COUNT" if field.type.startswith("Count<") else "SIZE")
            if field.type == "DatabaseVersion":
                marks.append("VERSION")
            if field.type == "String":
                marks.append("IN_PLACE")
            if field.always:
                marks.append("ALWAYS_IN_2K" if (struct.name, field.code) in ALWAYS_IN_2K else "ALWAYS")
            marks += ["RM2K3"] * field.is2k3
            out.append(f"    0x{field.code:02X} {' '.join([path, *marks])},")
        out.append("});\n")
    out.append("/// Makes every structure by its name in liblcf, for the comparison with the original.")
    out.append("pub(crate) const STRUCTS: &[(&str, Create)] = &[")
    out += [f'("{name}", || Box::new({name}::default())),' for name in sorted(struct.name for struct in tables.structs)]
    out.append("];")
    return "\n".join(out)


def main():
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    target = Path(sys.argv[2]) if len(sys.argv) == 3 else Path(__file__).resolve().parents[1] / "src/lcf/generated.rs"
    code = subprocess.run(["rustfmt", "--edition", "2024"], input=generate(Tables(Path(sys.argv[1]))).encode(),
                          stdout=subprocess.PIPE, check=True).stdout
    target.write_bytes(code)


if __name__ == "__main__":
    main()
