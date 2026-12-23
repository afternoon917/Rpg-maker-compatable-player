//! Writing of XML as `lcf2xml` prints it (`XmlWriter` of liblcf).

use std::fmt::{Display, Write};

use super::Engine;

pub(crate) struct XmlWriter {
    out: String,
    pub engine: Engine,
    indent: usize,
    at_line_start: bool,
}

impl XmlWriter {
    pub fn new(engine: Engine) -> Self {
        Self {
            out: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n".to_owned(),
            engine,
            indent: 0,
            at_line_start: true,
        }
    }

    pub fn finish(self) -> String {
        self.out
    }

    /// Writes an element. `id` is its attribute.
    pub fn element(&mut self, name: &str, id: Option<i32>, content: impl FnOnce(&mut Self)) {
        self.new_line();
        self.start_line();
        self.out.push('<');
        self.out.push_str(name);
        if let Some(id) = id {
            // Longer numbers are cut off, as in the original.
            let digits = format!("{id:04}");
            self.put(format_args!(" id=\"{}\"", &digits[..digits.len().min(5)]));
        }
        self.out.push('>');
        self.indent += 1;
        content(self);
        self.indent -= 1;
        self.start_line();
        self.put(format_args!("</{name}>"));
        self.new_line();
    }

    pub fn value(&mut self, value: impl Display) {
        self.start_line();
        self.put(format_args!("{value}"));
    }

    pub fn flag(&mut self, value: bool) {
        self.value(if value { 'T' } else { 'F' });
    }

    pub fn list<T>(&mut self, items: &[T], mut write: impl FnMut(&mut Self, &T)) {
        self.start_line();
        for (index, item) in items.iter().enumerate() {
            if index > 0 {
                self.out.push(' ');
            }
            write(self, item);
        }
    }

    pub fn text(&mut self, text: &str) {
        self.start_line();
        for c in text.chars() {
            match c {
                '<' => self.out.push_str("&lt;"),
                '>' => self.out.push_str("&gt;"),
                '&' => self.out.push_str("&amp;"),
                '\n' | '\r' | '\t' => self.out.push(c),
                '\0'..' ' => self.put(format_args!("&#x{:04x};", 0xE000 + u32::from(c))),
                _ => self.out.push(c),
            }
        }
    }

    /// Writes a number like C's `%g`.
    pub fn float(&mut self, value: f64) {
        self.value(general(value));
    }

    fn put(&mut self, text: std::fmt::Arguments) {
        self.out.write_fmt(text).expect("a String takes any text");
    }

    fn new_line(&mut self) {
        if !self.at_line_start {
            self.out.push('\n');
            self.at_line_start = true;
        }
    }

    fn start_line(&mut self) {
        if self.at_line_start {
            self.out.extend(std::iter::repeat_n(' ', self.indent));
            self.at_line_start = false;
        }
    }
}

/// `%g`: at most 6 digits, without zeros at the end.
fn general(value: f64) -> String {
    let sign = if value.is_sign_negative() { "-" } else { "" };
    if value.is_nan() {
        return format!("{sign}nan");
    }
    let text = format!("{:.5e}", value.abs());
    let Some((digits, exponent)) = text.split_once('e') else {
        return format!("{sign}inf");
    };
    let digits = digits.replace('.', "");
    let digits = digits.trim_end_matches('0');
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let split = |digits: &str, at: usize| {
        if digits.len() > at {
            format!("{}.{}", &digits[..at], &digits[at..])
        } else {
            format!("{digits:0<at$}")
        }
    };
    match exponent {
        0..6 => format!("{sign}{}", split(digits, exponent as usize + 1)),
        -4..0 => format!("{sign}0.{:0>1$}{digits}", "", -exponent as usize - 1),
        _ => {
            let mark = if exponent < 0 { '-' } else { '+' };
            format!("{sign}{}e{mark}{:02}", split(digits, 1), exponent.abs())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_like_printf() {
        for (value, text) in [
            (0.0, "0"),
            (-0.0, "-0"),
            (100.0, "100"),
            (0.1, "0.1"),
            (-12.5, "-12.5"),
            (36836.125, "36836.1"),
            (999999.5, "1e+06"),
            (1234567.0, "1.23457e+06"),
            (0.0001, "0.0001"),
            (0.00001234, "1.234e-05"),
            (1e100, "1e+100"),
            (100000.5, "100000"),
            (f64::INFINITY, "inf"),
            (-f64::NAN.abs(), "-nan"),
        ] {
            assert_eq!(general(value), text);
        }
    }

    #[test]
    fn elements() {
        let mut xml = XmlWriter::new(Engine::Rm2k);
        xml.element("a", None, |xml| {
            xml.element("b", Some(7), |xml| xml.text("<\n\x01>"));
            xml.element("c", Some(1234567), |xml| {
                xml.list(&[1, 2], |xml, i| xml.value(i))
            });
            xml.element("d", Some(-1), |_| {});
        });
        let expected = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<a>\n \
            <b id=\"0007\">&lt;\n&#xe001;&gt;</b>\n <c id=\"12345\">1 2</c>\n <d id=\"-001\"></d>\n</a>\n";
        assert_eq!(xml.finish(), expected);
    }
}
