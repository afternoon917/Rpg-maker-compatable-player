use unicode_normalization::UnicodeNormalization;

/// The form in which names of files are compared: compatibility forms unified, lower case.
pub fn normalize(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    let lower = convert(text, str::to_lowercase);
    let normal = convert(&lower, |part| part.nfkc().collect());
    // The original's buffer has this size; if the result does not fit, it is not used
    let units = |text: &str| text.encode_utf16().count();
    if units(&normal) > units(&lower) * 2 + 1 {
        return lower;
    }
    normal
}

/// Applies `change` to the parts between characters that are too new.
fn convert(text: &str, change: impl Fn(&str) -> String) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(is_too_new) {
        result += &change(&rest[..at]);
        let mut characters = rest[at..].chars();
        result.extend(characters.next());
        rest = characters.as_str();
    }
    result += &change(rest);
    result
}

/// Characters that Unicode 15.1 (ICU 74, in the reference build on the PC) does not have and
/// that therefore stay as they are. Rust and `unicode-normalization` have newer tables.
/// Only those that would change or influence their neighbours are listed.
fn is_too_new(character: char) -> bool {
    matches!(
        u32::from(character),
        0x558
            | 0x58b..=0x58c
            | 0x5c8..=0x5c9
            | 0x897
            | 0x1acf..=0x1af0
            | 0x1c89..=0x1c8a
            | 0x209d..=0x209f
            | 0xa7cb..=0xa7cf
            | 0xa7d2
            | 0xa7d4
            | 0xa7da..=0xa7f1
            | 0x105c9..=0x105e4
            | 0x107bb..=0x107bf
            | 0x10d4e..=0x10d85
            | 0x10ec5..=0x10efc
            | 0x11382..=0x113e2
            | 0x11b60..=0x11b66
            | 0x11dd9
            | 0x11f5a
            | 0x1611e..=0x1612f
            | 0x16d40..=0x16d6c
            | 0x16ea0..=0x16ed3
            | 0x16ff2..=0x16ff3
            | 0x1b123..=0x1b126
            | 0x1ccd6..=0x1ccf9
            | 0x1d127..=0x1d128
            | 0x1d250..=0x1d281
            | 0x1d6a6
            | 0x1df95..=0x1dfff
            | 0x1e5ee..=0x1e6ff
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_compared_without_case_and_width() {
        assert_eq!(normalize("ＴＩＴＬＥ１.PNG"), "title1.png");
        assert_eq!(normalize("ﾀｲﾄﾙ"), "タイトル");
        assert_eq!(normalize("\u{1100}\u{1161}"), "가");
        assert_eq!(normalize("ΟΔΟΣ"), "οδος");
        assert_eq!(normalize("\u{130}"), "i\u{307}");
    }

    #[test]
    fn a_much_longer_result_is_not_used() {
        assert_eq!(normalize("½"), "1\u{2044}2");
        assert_eq!(normalize("½½"), "½½");
        assert_eq!(normalize("ﷺA"), "ﷺa");
    }

    #[test]
    fn characters_after_unicode_15_1_stay() {
        assert_eq!(normalize("\u{1c89}Ａ\u{1ccd6}Ｂ"), "\u{1c89}a\u{1ccd6}b");
    }
}
