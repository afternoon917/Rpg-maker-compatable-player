//! Finds the encoding of a game that names none: `ReaderUtil::DetectEncodings` of liblcf with
//! the charset detector of ICU, which it uses.
//!
//! The trial of the candidates with the file names of the game is `setup::find_encoding`.

/// Names of encodings, the most likely one first. `text` has the bytes of the files.
/// Short texts are repeated until ICU is sure (`DetectEncodings(std::string_view)`).
pub fn detect_encodings(text: &[u8]) -> Vec<&'static str> {
    todo!("Text")
}

/// `ucsdet_detectAll`: names of ICU with their confidence from 0 to 100, highest first.
pub fn detect_all(text: &[u8]) -> Vec<(&'static str, i32)> {
    todo!("Text: csdetect.cpp, csrsbcs.cpp, csrmbcs.cpp, csrucode.cpp, csrutf8.cpp, csr2022.cpp")
}
