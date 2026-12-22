use crate::lexicon::is_english_homograph;
use crate::phonotactics::is_valid_unaccented_vn_syllable;

/// Guard for non-Vietnamese tokens such as code identifiers (`camelCase`, `snake_case`),
/// URLs (`https://...`), file paths (`C:\...`), emails, and CLI flags.
#[derive(Debug, Clone, Default)]
pub struct TokenGuard {
    pub raw_mode: bool,
    pub saw_lowercase: bool,
    pub saw_digit: bool,
}

impl TokenGuard {
    pub fn reset(&mut self) {
        self.raw_mode = false;
        self.saw_lowercase = false;
        self.saw_digit = false;
    }

    /// Updates token state for an incoming non-delimiter character.
    /// Returns `true` if the current token should stay in raw ASCII mode.
    pub fn observe_char(&mut self, ch: char, is_first_char: bool) -> bool {
        if self.raw_mode {
            return true;
        }
        if ch.is_ascii_lowercase() {
            self.saw_lowercase = true;
        } else if ch.is_ascii_uppercase() {
            // Internal uppercase after a lowercase char indicates camelCase (e.g. `myVar`, `getItem`).
            if !is_first_char && self.saw_lowercase {
                self.raw_mode = true;
            }
        } else if ch.is_ascii_digit() {
            self.saw_digit = true;
        }
        self.raw_mode
    }

    /// Delimiters that keep us inside the same compound token (code/URL/path/email).
    pub fn is_continuing_symbol(ch: char) -> bool {
        matches!(ch, '_' | '/' | '\\' | ':' | '@' | '-')
    }
}

/// How the current sentence reads so far, judged from the words already committed.
#[derive(Debug, Clone, Default)]
pub struct ContextTracker {
    /// 0 = no English evidence next to the caret, 1 = one English-looking word (often just a
    /// loanword: `team`, `server`), 2 = an English function word or several English words in a row.
    english: u8,
    vietnamese_seen: bool,
    english_words: u8,
    after_apostrophe: bool,
    after_full_stop: bool,
}

impl ContextTracker {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn is_english_context(&self) -> bool {
        self.english > 0
    }

    pub fn is_strong_english_context(&self) -> bool {
        self.english >= 2
    }

    /// The word before the caret belongs to a Vietnamese passage.
    pub fn is_vietnamese_context(&self) -> bool {
        self.vietnamese_seen && self.english == 0
    }

    pub fn vietnamese_seen(&self) -> bool {
        self.vietnamese_seen
    }

    pub fn force_english(&mut self) {
        self.english = 2;
    }

    /// Called for a delimiter that directly follows a word.
    pub fn after_word_delimiter(&mut self, ch: char) {
        self.after_apostrophe = ch == '\'';
        self.after_full_stop = ch == '.';
        if matches!(ch, '!' | '?' | ';') {
            self.end_sentence();
        }
    }

    /// Called for a delimiter that does not directly follow a word.
    pub fn after_loose_delimiter(&mut self, ch: char) {
        self.after_apostrophe = false;
        // `done. ` ends a sentence, `config.toml` does not.
        let ended = ch == ' ' && self.after_full_stop;
        self.after_full_stop = false;
        if ended || matches!(ch, '!' | '?' | ';') {
            self.end_sentence();
        } else if matches!(ch, '\n' | '\r' | ',') {
            self.reset();
        }
    }

    /// Someone writing purely in English keeps doing so in the next sentence.
    fn end_sentence(&mut self) {
        let english = if !self.vietnamese_seen && self.english_words >= 3 {
            2
        } else {
            0
        };
        self.reset();
        self.english = english;
        if english > 0 {
            self.english_words = 3;
        }
    }

    pub fn record_word(
        &mut self,
        lower_raw: &str,
        was_auto_restored_english: bool,
        committed_vietnamese_diacritic: bool,
    ) {
        // `don't`, `it's`, `you're`: the tail says nothing about the language.
        let is_contraction_tail = std::mem::take(&mut self.after_apostrophe)
            && matches!(lower_raw, "d" | "ll" | "m" | "re" | "s" | "t" | "ve");
        self.after_full_stop = false;
        if is_contraction_tail {
            return;
        }

        // Any word that legitimately kept Vietnamese diacritics/đ ends an English clause.
        if committed_vietnamese_diacritic {
            self.english = 0;
            self.english_words = 0;
            self.vietnamese_seen = true;
            return;
        }

        if is_strong_english_cue(lower_raw) {
            self.english = 2;
            self.english_words = self.english_words.saturating_add(1);
            return;
        }

        // Preserve English context across single-letter math/code variables (e.g. `const var x = max;`).
        if lower_raw.len() == 1 {
            self.english = self.english.saturating_sub(1);
            return;
        }

        let is_vn_syllable = is_valid_unaccented_vn_syllable(lower_raw);
        if was_auto_restored_english || !is_vn_syllable || is_weak_english_cue(lower_raw) {
            self.english = (self.english + 1).min(2);
            self.english_words = self.english_words.saturating_add(1);
        } else if is_english_homograph(lower_raw) {
            // `can`, `do`, `go`, `to`... fit both languages: they continue an all-English
            // sentence, but go back to Vietnamese as soon as the sentence has Vietnamese in it.
            if self.vietnamese_seen {
                self.english = 0;
            }
        } else {
            // `trong`, `anh`, `ngon`... only make sense in Vietnamese.
            self.english = 0;
            self.english_words = 0;
            self.vietnamese_seen = true;
        }
    }
}

/// Common English `-st` words vs Vietnamese `-ts` typing (`ruts`->`rút`, `tets`->`tét`, `nets`->`nét`).
/// Controlled by `EngineConfig::auto_restore_st_words`.
const ENGLISH_ST_WORDS: &[&str] = &[
    "best", "cast", "cost", "dust", "fast", "first", "host", "just", "last", "list", "lost",
    "most", "must", "nest", "post", "rest", "rust", "test", "vast", "vest", "west",
];

/// English grammar words nobody drops into a Vietnamese sentence on their own: one of these is
/// enough to call the passage English (`const` earns its place the same way). Kept strictly sorted for `binary_search`.
const STRONG_ENGLISH_CUES: &[&str] = &[
    "about", "after", "all", "and", "any", "are", "at", "because", "before", "but", "by",
    "const", "could", "did", "does", "else", "for", "from", "had", "has", "have", "here", "his", "how",
    "if", "into", "is", "it", "its", "let", "like", "many", "more", "most", "much", "must", "my",
    "need", "not", "now", "of", "only", "or", "other", "our", "out", "over", "please", "safe",
    "same", "see", "she", "should", "some", "than", "that", "the", "their", "them", "then",
    "there", "these", "they", "this", "those", "under", "very", "want", "was", "we", "were",
    "what", "when", "where", "which", "while", "who", "why", "will", "with", "would", "you",
    "your",
];

/// English words that look like unaccented Vietnamese syllables but point to English/code.
/// Weak: Vietnamese speakers also borrow them.
const WEAK_ENGLISH_CUES: &[&str] = &["hi", "main", "run"];

pub fn is_english_st_word(lower_raw: &str) -> bool {
    ENGLISH_ST_WORDS.binary_search(&lower_raw).is_ok()
}

pub fn is_strong_english_cue(lower_raw: &str) -> bool {
    STRONG_ENGLISH_CUES.binary_search(&lower_raw).is_ok()
}

fn is_weak_english_cue(lower_raw: &str) -> bool {
    WEAK_ENGLISH_CUES.binary_search(&lower_raw).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_strictly_sorted(list: &[&str], name: &str) {
        for w in list.windows(2) {
            assert!(
                w[0] < w[1],
                "{name} is not strictly sorted: `{}` >= `{}`",
                w[0],
                w[1]
            );
        }
    }

    #[test]
    fn static_word_lists_are_strictly_sorted() {
        assert_strictly_sorted(ENGLISH_ST_WORDS, "ENGLISH_ST_WORDS");
        assert_strictly_sorted(WEAK_ENGLISH_CUES, "WEAK_ENGLISH_CUES");
        assert_strictly_sorted(STRONG_ENGLISH_CUES, "STRONG_ENGLISH_CUES");
    }
}
