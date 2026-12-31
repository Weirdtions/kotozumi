//! Tsukasa (`tsukasa-dict`) provides offline lookup and furigana using Asakura for morphology.
pub mod morphology;
pub mod ruby;
pub mod bundled;
pub mod deinflector;
pub mod importer;
pub mod lookup;
pub mod vocabulary;

pub fn hiragana(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'ァ'..='ヶ' | 'ヽ'..='ヾ' => char::from_u32(c as u32 - 0x60).unwrap(),
            _ => c,
        })
        .collect()
}
pub fn invalid(e: impl std::fmt::Display) -> crate::error::AppError {
    crate::error::AppError::Validation(e.to_string())
}

#[cfg(test)]
mod tests;
