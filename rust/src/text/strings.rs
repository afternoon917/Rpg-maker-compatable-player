/// Text of a file that should be UTF-8. An invalid sequence is left out together
/// with all the bytes that its first byte announces, as `Utils::UTF8Next` does it.
pub fn read_utf8(bytes: &[u8]) -> String {
    read_sequences(bytes, |sequence| match sequence[0] {
        0..0xc2 => 1,
        0xc2..0xe0 => 2,
        0xe0..0xf0 => 3,
        0xf0.. => 4,
    })
}

/// The same for what the original reads with `Utils::DecodeUTF32`, for example `Tokenize`: less
/// is left out after a byte that begins two bytes or nothing.
pub fn decode_utf8(bytes: &[u8]) -> String {
    read_sequences(bytes, |sequence| match sequence {
        [0xc2..0xe0, 0x80..0xc0, ..] => 2,
        [0xe0..0xf0, ..] => 3,
        [0xf0..0xf5, ..] => 4,
        _ => 1,
    })
}

/// `length_of`: how many bytes at the start of a rest belong together
fn read_sequences(bytes: &[u8], length_of: impl Fn(&[u8]) -> usize) -> String {
    if let Ok(text) = str::from_utf8(bytes) {
        return text.to_owned();
    }
    let mut text = String::with_capacity(bytes.len());
    let mut rest = bytes;
    while !rest.is_empty() {
        let Some((character, after)) = rest.split_at_checked(length_of(rest)) else {
            break;
        };
        text.push_str(str::from_utf8(character).unwrap_or_default());
        rest = after;
    }
    text
}

/// Takes the next line from `rest`, without its end (`\n`, `\r` or `\r\n`).
pub fn read_line<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    if rest.is_empty() {
        return None;
    }
    let data = *rest;
    let length = data
        .iter()
        .position(|byte| matches!(byte, b'\n' | b'\r'))
        .unwrap_or(data.len());
    let (line, end) = data.split_at(length);
    *rest = end
        .strip_prefix(b"\r\n")
        .or_else(|| end.get(1..))
        .unwrap_or_default();
    Some(line)
}

/// Replaces placeholders such as `%S`. `values` has the upper case ASCII letter and the
/// text for each; the template may use the lower case letter as well.
pub fn replace_placeholders(template: &str, values: &[(char, &str)]) -> String {
    let mut text = template.to_owned();
    let mut found = text.find('%');
    while let Some(at) = found {
        let mut next = Some(at + 1);
        // `values` with other than ASCII letters would not work in the original either
        let kind = text[at + 1..].chars().next();
        let kind = kind.filter(|&kind| kind.is_ascii() && kind != '%');
        let value = kind.and_then(|kind| {
            let kind = kind.to_ascii_uppercase();
            values.iter().find(|value| value.0 == kind)
        });
        if let Some((_, value)) = value {
            text.replace_range(at..at + 2, value);
            // The original goes on at the last byte of the value. Without a value
            // that is one byte back, and when there is none it stops.
            next = (at + value.len()).checked_sub(1);
        }
        found = next.and_then(|next| {
            let rest = &text.as_bytes()[next..];
            Some(next + rest.iter().position(|&byte| byte == b'%')?)
        });
    }
    text
}

/// `isspace` of C, unlike `is_ascii_whitespace` with the vertical tab.
pub(super) fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t'..=b'\r')
}

/// `text` without white space at both ends.
pub(crate) fn trim(text: &[u8]) -> &[u8] {
    let start = text.iter().position(|&byte| !is_space(byte));
    let end = text.iter().rposition(|&byte| !is_space(byte));
    match (start, end) {
        (Some(start), Some(end)) => &text[start..=end],
        _ => &[],
    }
}

/// `atoi` of C on 64 bit systems: a number that is too large for `int` loses its upper bits.
pub(crate) fn atoi(text: &[u8]) -> i32 {
    let text = trim(text);
    let sign = if text.starts_with(b"-") { -1 } else { 1 };
    let digits = text.strip_prefix(b"-").or(text.strip_prefix(b"+"));
    digits
        .unwrap_or(text)
        .iter()
        .map_while(|&byte| char::from(byte).to_digit(10))
        .fold(0_i64, |number, digit| {
            let digit = sign * i64::from(digit);
            number.saturating_mul(10).saturating_add(digit)
        }) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_utf8_swallows_the_announced_length() {
        assert_eq!(read_utf8("가a".as_bytes()), "가a");
        assert_eq!(read_utf8(b"a\xffbcde"), "ae");
        assert_eq!(read_utf8(b"a\x80\xc0b\xe3\x81"), "ab");
        // "Grüße, ä" in Windows-1252, and what has three and four bytes
        let bytes = b"Gr\xfc\xdfe, \xe4";
        assert_eq!(read_utf8(bytes), "Gr ");
        assert_eq!(decode_utf8(bytes), "Gre, ");
        assert_eq!(
            decode_utf8(b"\xc3\xa4\xc3b\xe4bcd\xf1bcde\xf5f\xc3"),
            "\u{e4}bdef"
        );
    }

    #[test]
    fn lines_end_in_three_ways() {
        let mut rest: &[u8] = b"a\r\n\rb\nc";
        let lines: Vec<_> = std::iter::from_fn(|| read_line(&mut rest)).collect();
        assert_eq!(lines, [&b"a"[..], b"", b"b", b"c"]);
    }

    #[test]
    fn placeholders_keep_the_quirks_of_the_original() {
        let values = [('S', "슬라임"), ('V', "12"), ('U', ""), ('P', "5%")];
        assert_eq!(
            replace_placeholders("%S: %v, %x %", &values),
            "슬라임: 12, %x %"
        );
        assert_eq!(replace_placeholders("%%V", &values), "%12");
        // An empty value at the start ends the search
        assert_eq!(replace_placeholders("%U%V", &values), "%V");
        assert_eq!(replace_placeholders(" %U%V", &values), " 12");
        // A percent sign at the end of a value takes part in the search
        assert_eq!(replace_placeholders("%PV", &values), "512");
        assert_eq!(
            replace_placeholders("%é%V", &[('é', "x"), ('V', "1")]),
            "%é1"
        );
    }

    #[test]
    fn numbers_like_atoi() {
        assert_eq!(atoi(b" \x0b\n+949x"), 949);
        assert_eq!(atoi(b"-12"), -12);
        assert_eq!(atoi(b"4294968228"), 932);
        assert_eq!(atoi(b"99999999999999999999"), -1);
        assert_eq!(atoi(b"-99999999999999999999"), 0);
        for nothing in [&b""[..], b"-", b"+-1", b"x1"] {
            assert_eq!(atoi(nothing), 0);
        }
    }
}
