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

/// Tracks whether recent committed words indicate an English phrase/clause.
#[derive(Debug, Clone, Default)]
pub struct ContextTracker {
    english_streak: u8,
}

impl ContextTracker {
    pub fn reset(&mut self) {
        self.english_streak = 0;
    }

    pub fn is_english_context(&self) -> bool {
        self.english_streak > 0
    }

    pub fn force_english(&mut self) {
        self.english_streak = 2;
    }

    pub fn record_word(
        &mut self,
        lower_raw: &str,
        was_auto_restored_english: bool,
        committed_vietnamese_diacritic: bool,
    ) {
        // Any word that legitimately kept Vietnamese diacritics/đ ends an English clause.
        if committed_vietnamese_diacritic {
            self.english_streak = 0;
            return;
        }

        if was_auto_restored_english || is_strong_english_cue(lower_raw) {
            self.english_streak = 2;
            return;
        }

        // Preserve English context across single-letter math/code variables (e.g. `const var x = max;`).
        if lower_raw.len() == 1 {
            self.english_streak = self.english_streak.saturating_sub(1);
            return;
        }

        // Words that cannot be valid unaccented Vietnamese syllables (`bug`, `git`, `safe`, `code`, `game`)
        // establish English context; valid unaccented Vietnamese syllables (`xe`, `trong`, `ngon`, `xanh`)
        // reset English context so subsequent Vietnamese words like `ô tô` or `cả` stay Vietnamese.
        if !is_valid_unaccented_vn_syllable(lower_raw) {
            self.english_streak = 2;
        } else {
            self.english_streak = 0;
        }
    }
}

/// Ultra-safe English words whose Telex transformation is NOT a normal standalone Vietnamese word.
/// Ambiguous words (`sex`/`sẽ`, `this`/`thí`, `car`/`cả`, `max`/`mã`, `too`/`tô`, `box`/`bõ`,
/// `mix`/`mĩ`, `us`/`ú`) are intentionally NOT here — they live in `CONTEXT_ENGLISH_AMBIGUOUS`.
const ALWAYS_ENGLISH_OVERRIDE: &[&str] = &[
    "dad", "did", "does", "goes", "her", "is", "or", "see", "war", "wax",
];

/// Common English `-st` words vs Vietnamese `-ts` typing (`ruts`->`rút`, `tets`->`tét`, `nets`->`nét`).
/// Controlled by `EngineConfig::auto_restore_st_words`.
const ENGLISH_ST_WORDS: &[&str] = &[
    "best", "cast", "cost", "dust", "fast", "first", "host", "just", "last", "list", "lost",
    "most", "must", "nest", "post", "rest", "rust", "test", "vast", "vest", "west",
];

/// Words that are valid Vietnamese with diacritics AND common English words.
/// Kept Vietnamese by default; restored to English only when `ContextTracker::is_english_context()`.
const CONTEXT_ENGLISH_AMBIGUOUS: &[&str] = &[
    "as", "bar", "boot", "box", "car", "for", "has", "his", "max", "mix", "root", "sex", "six",
    "tar", "tax", "this", "too", "tree", "us", "var", "was",
];

/// Unambiguously English function/tech words (with collisions like `a`, `an`, `be`, `can`, `do`,
/// `go`, `he`, `i`, `in`, `may`, `me`, `no`, `on`, `so`, `to` removed).
/// Kept strictly sorted for `binary_search`.
const STRONG_ENGLISH_CUES: &[&str] = &[
    "about", "add", "after", "all", "and", "any", "are", "async", "at", "await", "because",
    "before", "big", "build", "but", "by", "cargo", "check", "class", "code", "commit", "const",
    "could", "create", "data", "def", "delete", "dev", "did", "docker", "does", "done", "else",
    "enum", "error", "export", "false", "file", "find", "fix", "fn", "for", "from", "function",
    "get", "git", "good", "had", "have", "hello", "help", "here", "hi", "how", "if", "impl",
    "import", "into", "is", "it", "its", "just", "keep", "let", "like", "linux", "list", "local",
    "log", "main", "make", "many", "match", "merge", "more", "most", "much", "must", "my", "need",
    "new", "not", "now", "npm", "null", "of", "off", "ok", "only", "open", "or", "other", "our",
    "out", "over", "package", "ping", "please", "pub", "pull", "push", "read", "repo", "return",
    "run", "rust", "same", "save", "see", "send", "server", "set", "she", "should", "show",
    "some", "start", "state", "static", "stop", "struct", "test", "than", "that", "the", "their",
    "them", "then", "there", "these", "they", "this", "those", "true", "try", "type", "under",
    "up", "update", "use", "user", "using", "value", "very", "want", "was", "we", "were", "what",
    "when", "where", "which", "while", "who", "why", "will", "windows", "with", "work", "world",
    "would", "write", "you", "your",
];

pub fn is_always_english_override(lower_raw: &str) -> bool {
    ALWAYS_ENGLISH_OVERRIDE.binary_search(&lower_raw).is_ok()
}

pub fn is_english_st_word(lower_raw: &str) -> bool {
    ENGLISH_ST_WORDS.binary_search(&lower_raw).is_ok()
}

pub fn is_context_english_ambiguous(lower_raw: &str) -> bool {
    CONTEXT_ENGLISH_AMBIGUOUS.binary_search(&lower_raw).is_ok()
}

pub fn is_strong_english_cue(lower_raw: &str) -> bool {
    STRONG_ENGLISH_CUES.binary_search(&lower_raw).is_ok()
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
        assert_strictly_sorted(ALWAYS_ENGLISH_OVERRIDE, "ALWAYS_ENGLISH_OVERRIDE");
        assert_strictly_sorted(ENGLISH_ST_WORDS, "ENGLISH_ST_WORDS");
        assert_strictly_sorted(CONTEXT_ENGLISH_AMBIGUOUS, "CONTEXT_ENGLISH_AMBIGUOUS");
        assert_strictly_sorted(STRONG_ENGLISH_CUES, "STRONG_ENGLISH_CUES");
    }
}
