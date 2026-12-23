//! Text encodings, normalisation of names and INI files.

use unicode_normalization::UnicodeNormalization;

/// Encoding of the texts in a game's files.
#[derive(Clone, Copy, Debug)]
pub struct Encoding(&'static encoding_rs::Encoding);

impl Encoding {
    /// `name` is a Windows code page such as `1252` or `932`, or a name such as `UTF-8`.
    pub fn for_name(name: &str) -> Option<Self> {
        let label = match name {
            "932" => "shift_jis",
            "936" => "gbk",
            "949" => "euc-kr",
            "950" => "big5",
            "65001" => "utf-8",
            page if page.len() == 4 && page.starts_with("125") => {
                return encoding_rs::Encoding::for_label(format!("windows-{page}").as_bytes())
                    .map(Self);
            }
            other => other,
        };
        encoding_rs::Encoding::for_label(label.as_bytes()).map(Self)
    }

    pub fn decode(&self, bytes: &[u8]) -> String {
        self.0.decode_without_bom_handling(bytes).0.into_owned()
    }

    pub fn encode(&self, text: &str) -> Vec<u8> {
        self.0.encode(text).0.into_owned()
    }
}

/// The form in which names of files are compared: compatibility forms unified, lower case.
pub fn normalize(text: &str) -> String {
    text.nfkc().flat_map(char::to_lowercase).nfkc().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_pages_are_known() {
        let korean = Encoding::for_name("949").unwrap();
        assert_eq!(korean.decode(&[0xb0, 0xa1]), "가");
        assert_eq!(korean.encode("가"), [0xb0, 0xa1]);
        assert!(Encoding::for_name("1").is_none());
    }

    #[test]
    fn names_are_compared_without_case_and_width() {
        assert_eq!(normalize("ＴＩＴＬＥ１"), "title1");
    }
}
