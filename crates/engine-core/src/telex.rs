use crate::bilingual::{
    is_english_st_word, is_strong_english_cue, ContextTracker, TokenGuard,
};
use crate::lexicon::{classify, is_english_double, is_english_homograph, Collision};
use crate::phonotactics::{
    is_stop_coda, is_valid_coda, is_valid_onset_prefix, is_valid_syllable,
    is_valid_unaccented_vn_syllable,
};
use crate::vn_chars::{
    ascii_to_base_vowel, compose_d, shape_allowed_for, BaseVowel, InputMethod, Tone, ToneRule,
    VowelShape, VowelSlot,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineConfig {
    pub method: InputMethod,
    pub tone_rule: ToneRule,
    pub bilingual_auto_restore: bool,
    pub auto_restore_st_words: bool,
    pub always_vietnamese: Vec<String>,
    pub always_english: Vec<String>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            method: InputMethod::SimpleTelex,
            tone_rule: ToneRule::Modern,
            bilingual_auto_restore: true,
            auto_restore_st_words: true,
            always_vietnamese: Vec::new(),
            always_english: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
struct FlipSnapshot {
    vi_form: String,
    raw_form: String,
    currently_raw: bool,
    trailing_delim: Option<char>,
}

/// The word just committed by a delimiter, kept so Backspace over that delimiter can reopen it.
#[derive(Debug, Clone)]
struct ReopenInfo {
    raw: Vec<char>,
    /// Exactly what is on screen for the word (without the delimiter).
    screen: String,
    restored_raw: bool,
    active_vi_candidate: Option<String>,
}

/// An ambiguous word that opened the sentence and was kept Vietnamese for lack of evidence
/// (`this ` -> `thí `). Fixed up if the very next word proves the sentence is English.
#[derive(Debug, Clone)]
struct Revisable {
    raw: String,
    screen: String,
    delim: char,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyOutput {
    PassThrough,
    Replace { backspaces: usize, text: String },
}

#[derive(Debug, Clone)]
pub struct Engine {
    config: EngineConfig,
    raw: Vec<char>,
    displayed: String,
    restored_raw: bool,
    /// Set when Backspace trimmed a word that had fallen back to raw text: the next typed
    /// character re-checks whether the remaining raw keys form a Vietnamese syllable again.
    resume_pending: bool,
    transformed: bool,
    active_vi_candidate: Option<String>,
    last_committed: Option<FlipSnapshot>,
    reopen: Option<ReopenInfo>,
    revisable: Option<Revisable>,
    token_guard: TokenGuard,
    context: ContextTracker,

    // Active syllable structure
    onset: String,
    onset_cases: Vec<bool>,
    d_bar: bool,
    vowels: Vec<VowelSlot>,
    coda: String,
    coda_cases: Vec<bool>,
    tone: Tone,
}

impl Engine {
    pub fn new(config: EngineConfig) -> Self {
        Self {
            config,
            raw: Vec::with_capacity(32),
            displayed: String::with_capacity(32),
            restored_raw: false,
            resume_pending: false,
            transformed: false,
            active_vi_candidate: None,
            last_committed: None,
            reopen: None,
            revisable: None,
            token_guard: TokenGuard::default(),
            context: ContextTracker::default(),
            onset: String::with_capacity(8),
            onset_cases: Vec::with_capacity(8),
            d_bar: false,
            vowels: Vec::with_capacity(4),
            coda: String::with_capacity(4),
            coda_cases: Vec::with_capacity(4),
            tone: Tone::None,
        }
    }

    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    pub fn set_config(&mut self, config: EngineConfig) {
        self.config = config;
        self.reset_sentence();
    }

    /// Resets only the current word buffer (called on word boundaries).
    pub fn reset_word(&mut self) {
        self.raw.clear();
        self.displayed.clear();
        self.restored_raw = false;
        self.resume_pending = false;
        self.transformed = false;
        self.active_vi_candidate = None;
        self.reopen = None;
        self.token_guard.reset();
        self.clear_syllable();
    }

    /// The text around the caret changed in a way the engine did not follow (held key, F-key...):
    /// forget the current word and anything that relies on the previous one still being there.
    pub fn interrupt_word(&mut self) {
        self.reset_word();
        self.last_committed = None;
        self.revisable = None;
    }

    /// Resets both current word buffer and sentence/context tracker (Enter, navigation, focus change).
    pub fn reset_sentence(&mut self) {
        self.interrupt_word();
        self.context.reset();
    }

    fn clear_syllable(&mut self) {
        self.onset.clear();
        self.onset_cases.clear();
        self.d_bar = false;
        self.vowels.clear();
        self.coda.clear();
        self.coda_cases.clear();
        self.tone = Tone::None;
    }

    pub fn handle_backspace(&mut self) {
        self.last_committed = None;
        self.revisable = None;
        let reopen = self.reopen.take();
        if self.displayed.is_empty() {
            self.reset_word();
            // Backspace over the delimiter that just ended a word: continue editing that word.
            if let Some(info) = reopen {
                self.reopen_word(info);
            }
            return;
        }
        if self.restored_raw || self.token_guard.raw_mode {
            self.raw.pop();
            self.displayed.pop();
            if self.displayed.is_empty() {
                self.reset_word();
                return;
            }
            // The character that forced raw mode may be the one just deleted (stray vowel,
            // digit, camelCase capital...). Re-evaluate so the word can turn Vietnamese again
            // once the user keeps typing.
            self.refresh_token_guard();
            if !self.token_guard.raw_mode {
                self.restored_raw = true; // screen text is raw until the next key re-checks it
                self.resume_pending = self.active_vi_candidate.is_none();
            }
            return;
        }

        if !self.coda.is_empty() {
            self.coda.pop();
            self.coda_cases.pop();
        } else if !self.vowels.is_empty() {
            let last_idx = self.vowels.len() - 1;
            if self.tone_target_index() == Some(last_idx) {
                self.tone = Tone::None;
            }
            self.vowels.pop();
            if self.vowels.is_empty() && self.onset == "gi" {
                self.onset.pop();
                let i_upper = self.onset_cases.pop().unwrap_or(false);
                self.vowels
                    .push(VowelSlot::new(BaseVowel::I, VowelShape::Plain, i_upper));
            }
        } else if !self.onset.is_empty() {
            self.onset.pop();
            self.onset_cases.pop();
            if self.onset.is_empty() {
                self.d_bar = false;
            }
        }

        // The editor only deletes the last character; it does not move the tone mark. Keep tracking
        // what is really on screen (`hoàn` -> `hoà`), the next key re-renders it (`hòa`).
        self.displayed.pop();
        if self.displayed.is_empty() {
            self.reset_word();
            return;
        }
        self.raw = self.rebuild_raw_from_syllable();
        let raw_str: String = self.raw.iter().collect();
        self.transformed = self.displayed != raw_str;
    }

    /// Restores the editing state of a word whose trailing delimiter was just deleted.
    /// Leaves the engine with an empty word if the on-screen text cannot be reconciled.
    fn reopen_word(&mut self, info: ReopenInfo) {
        if info.raw.is_empty() {
            return;
        }
        self.raw = info.raw;
        self.refresh_token_guard();
        if self.token_guard.raw_mode {
            self.reset_word();
            return;
        }
        if info.restored_raw {
            self.displayed = info.screen;
            self.restored_raw = true;
            self.resume_pending = info.active_vi_candidate.is_none();
            self.active_vi_candidate = info.active_vi_candidate;
            return;
        }
        let len = self.raw.len();
        if self.try_resume_syllable(len) && self.render_syllable() == info.screen {
            let raw_str: String = self.raw.iter().collect();
            self.transformed = info.screen != raw_str;
            self.displayed = info.screen;
        } else {
            self.reset_word();
        }
    }

    /// Recomputes the raw-token guard from the remaining raw keys after a Backspace.
    fn refresh_token_guard(&mut self) {
        self.token_guard.reset();
        let is_vni = self.config.method == InputMethod::Vni;
        for (i, &c) in self.raw.iter().enumerate() {
            if TokenGuard::is_continuing_symbol(c) || (!is_vni && c.is_ascii_digit()) {
                self.token_guard.raw_mode = true;
            } else {
                self.token_guard.observe_char(c, i == 0);
            }
        }
        if self.raw.len() >= 24 {
            self.token_guard.raw_mode = true;
        }
    }

    /// Replays `raw[..prefix_len]` into a fresh syllable. Returns `false` (leaving the syllable
    /// empty) when those keys do not form a Vietnamese syllable prefix.
    fn try_resume_syllable(&mut self, prefix_len: usize) -> bool {
        self.clear_syllable();
        let prefix: Vec<char> = self.raw[..prefix_len].to_vec();
        let mut ok = true;
        for c in prefix {
            if !c.is_ascii_alphanumeric()
                || (self.config.method != InputMethod::Vni && c.is_ascii_digit())
                || !self.apply_key(c.to_ascii_lowercase(), c.is_ascii_uppercase())
            {
                ok = false;
                break;
            }
        }
        ok = ok
            && is_valid_syllable(
                &self.onset,
                self.d_bar,
                &self.vowels,
                &self.coda,
                self.tone,
                false,
            );
        if !ok {
            self.clear_syllable();
        }
        ok
    }

    fn rebuild_raw_from_syllable(&self) -> Vec<char> {
        let mut raw = Vec::with_capacity(
            self.onset.len() + self.vowels.len() * 2 + self.coda.len() + 2,
        );
        let is_vni = self.config.method == InputMethod::Vni;

        for (i, ch) in self.onset.chars().enumerate() {
            let is_upper = self.onset_cases.get(i).copied().unwrap_or(false);
            raw.push(if is_upper {
                ch.to_ascii_uppercase()
            } else {
                ch
            });
            if i == 0 && ch == 'd' && self.d_bar {
                raw.push(if is_vni { '9' } else { 'd' });
            }
        }

        for (i, slot) in self.vowels.iter().enumerate() {
            let base_lower = match slot.base {
                BaseVowel::A => 'a',
                BaseVowel::E => 'e',
                BaseVowel::I => 'i',
                BaseVowel::O => 'o',
                BaseVowel::U => 'u',
                BaseVowel::Y => 'y',
            };
            raw.push(if slot.is_upper {
                base_lower.to_ascii_uppercase()
            } else {
                base_lower
            });
            if slot.shape != VowelShape::Plain {
                let skip_u_horn_marker = !is_vni
                    && slot.base == BaseVowel::U
                    && slot.shape == VowelShape::Horn
                    && self
                        .vowels
                        .get(i + 1)
                        .is_some_and(|next| next.base == BaseVowel::O && next.shape == VowelShape::Horn);
                if !skip_u_horn_marker {
                    let marker = match (is_vni, slot.shape) {
                        (true, VowelShape::Circumflex) => '6',
                        (true, VowelShape::Horn) => '7',
                        (true, VowelShape::Breve) => '8',
                        (false, VowelShape::Circumflex) => base_lower,
                        (false, VowelShape::Horn | VowelShape::Breve) => 'w',
                        (_, VowelShape::Plain) => unreachable!(),
                    };
                    raw.push(marker);
                }
            }
        }

        for (i, ch) in self.coda.chars().enumerate() {
            let is_upper = self.coda_cases.get(i).copied().unwrap_or(false);
            raw.push(if is_upper {
                ch.to_ascii_uppercase()
            } else {
                ch
            });
        }

        if self.tone != Tone::None {
            let tone_ch = match (is_vni, self.tone) {
                (true, Tone::Sac) => '1',
                (true, Tone::Huyen) => '2',
                (true, Tone::Hoi) => '3',
                (true, Tone::Nga) => '4',
                (true, Tone::Nang) => '5',
                (false, Tone::Sac) => 's',
                (false, Tone::Huyen) => 'f',
                (false, Tone::Hoi) => 'r',
                (false, Tone::Nga) => 'x',
                (false, Tone::Nang) => 'j',
                (_, Tone::None) => unreachable!(),
            };
            raw.push(tone_ch);
        }

        raw
    }

    /// Toggles the active word (mid-word) or the most recently committed word (right after
    /// Space/punctuation) between its Vietnamese form and its raw English form (`sẽ` <-> `sex`).
    pub fn flip_last_word(&mut self) -> KeyOutput {
        self.revisable = None;
        if !self.raw.is_empty() {
            let raw_str: String = self.raw.iter().collect();
            if !self.restored_raw && self.displayed != raw_str {
                let old = self.displayed.clone();
                self.active_vi_candidate = Some(old.clone());
                self.restored_raw = true;
                self.transformed = false;
                self.displayed = raw_str.clone();
                return diff_replace(&old, &raw_str);
            } else if self.restored_raw {
                if let Some(vi) = self.active_vi_candidate.clone() {
                    if vi != raw_str {
                        let old = self.displayed.clone();
                        self.restored_raw = false;
                        self.transformed = true;
                        self.displayed = vi.clone();
                        return diff_replace(&old, &vi);
                    }
                }
            }
            return KeyOutput::PassThrough;
        }

        if let Some(snap) = self.last_committed.as_mut() {
            let mut old_full = if snap.currently_raw {
                snap.raw_form.clone()
            } else {
                snap.vi_form.clone()
            };
            let mut new_full = if snap.currently_raw {
                snap.vi_form.clone()
            } else {
                snap.raw_form.clone()
            };
            if let Some(d) = snap.trailing_delim {
                old_full.push(d);
                new_full.push(d);
            }
            snap.currently_raw = !snap.currently_raw;
            self.reopen = None; // screen text changes under the saved word
            if snap.currently_raw {
                self.context.force_english();
            } else {
                self.context.reset();
            }
            return diff_replace(&old_full, &new_full);
        }

        KeyOutput::PassThrough
    }

    fn is_personal_vietnamese(&self, lower_raw: &str) -> bool {
        self.config
            .always_vietnamese
            .iter()
            .any(|w| w.eq_ignore_ascii_case(lower_raw))
    }

    fn is_personal_english(&self, lower_raw: &str) -> bool {
        self.config
            .always_english
            .iter()
            .any(|w| w.eq_ignore_ascii_case(lower_raw))
    }

    pub fn handle_delimiter(&mut self, ch: char) -> KeyOutput {
        if self.raw.is_empty() {
            // Any extra delimiter typed after a committed word means the text on screen no
            // longer ends with `<word><delim>`, so the flip snapshot would be stale.
            self.last_committed = None;
            self.reopen = None;
            self.revisable = None;
            self.context.after_loose_delimiter(ch);
            return KeyOutput::PassThrough;
        }

        // `:` and `-` directly after a word that was committed with Vietnamese diacritics are
        // ordinary punctuation (`Ghi chú:`, `tiếng-việt`), not the start of a code/URL token.
        // Untransformed tokens (`https:`, `C:`, `rust-lang`) still enter raw mode below.
        let vietnamese_punctuation = matches!(ch, ':' | '-')
            && self.transformed
            && !self.restored_raw
            && !self.token_guard.raw_mode;

        // Continuing symbols (`_`, `/`, `\`, `:`, `@`, `-`) keep us inside a code/URL/path token.
        if !vietnamese_punctuation && TokenGuard::is_continuing_symbol(ch) {
            self.last_committed = None;
            self.revisable = None;
            let output = if self.transformed && !self.restored_raw {
                let raw_str: String = self.raw.iter().collect();
                let mut text = raw_str.clone();
                text.push(ch);
                let out = diff_replace_with_suffix(&self.displayed, &raw_str, Some(ch));
                self.raw.push(ch);
                self.displayed = text;
                self.restored_raw = true;
                self.transformed = false;
                self.token_guard.raw_mode = true;
                out
            } else {
                self.raw.push(ch);
                self.displayed.push(ch);
                self.token_guard.raw_mode = true;
                KeyOutput::PassThrough
            };
            return output;
        }

        self.finish_word(Some(ch))
    }

    /// Ends the current word right before a key that leaves the text field or submits it (Enter,
    /// Tab), so the last word gets the same treatment as if Space had been typed. The caller must
    /// deliver the key itself after applying the returned edit.
    pub fn commit_before_control_key(&mut self) -> KeyOutput {
        let out = if self.raw.is_empty() {
            KeyOutput::PassThrough
        } else {
            self.finish_word(None)
        };
        self.reset_sentence();
        out
    }

    /// Final text of the current word: its Vietnamese form, or the raw keys for English words.
    fn resolve_word(&self, raw_str: &str, lower_raw: &str) -> String {
        if !self.config.bilingual_auto_restore || self.token_guard.raw_mode {
            return self.displayed.clone();
        }
        // Telex habit for forcing a literal letter: `thiss` -> `this`, `noww` -> `now`.
        if self.active_vi_candidate.is_none() && self.displayed.is_ascii() {
            if let Some(single) = collapse_escaped_key(lower_raw, self.config.method) {
                // `sooo`, `nooo` are drawn-out words, not escapes.
                let is_word = if single.ends_with(['a', 'e', 'o']) {
                    matches!(single, "bee" | "see" | "too" | "tree")
                } else {
                    classify(single).is_some() || self.is_personal_english(single)
                };
                if is_word && !is_english_double(lower_raw) {
                    return raw_str[..single.len()].to_string();
                }
            }
        }
        if self.restored_raw {
            return self.displayed.clone();
        }
        if !self.transformed {
            return self.displayed.clone();
        }

        let vietnamese = self.render_syllable();
        // Complete-syllable validation (catches un-circumflexed `ie`/`uo`/`ye`, open `ă`/`â`,
        // `q` without `u`, stop coda with `Tone::None`, etc.)
        let complete = is_valid_syllable(
            &self.onset,
            self.d_bar,
            &self.vowels,
            &self.coda,
            self.tone,
            true,
        );
        let english = if !complete && !self.is_unmistakably_vietnamese() {
            true
        } else if self.is_personal_vietnamese(lower_raw) {
            false
        } else if self.is_personal_english(lower_raw) {
            true
        } else if is_english_st_word(lower_raw) {
            self.config.auto_restore_st_words || self.context.is_english_context()
        } else {
            match classify(lower_raw) {
                Some(Collision::English) => true,
                Some(Collision::PreferEnglish) => !self.context.is_vietnamese_context(),
                Some(Collision::PreferVietnamese) => self.context.is_english_context(),
                Some(Collision::MostlyVietnamese) => self.context.is_strong_english_context(),
                None => false,
            }
        };
        if english {
            raw_str.to_string()
        } else {
            vietnamese
        }
    }

    /// A syllable that only misses its tone mark (`đươc`, `viêt`). English never types these key
    /// sequences, so showing `dduowc` would help nobody.
    fn is_unmistakably_vietnamese(&self) -> bool {
        if self.tone != Tone::None || !is_stop_coda(&self.coda) {
            return false;
        }
        let with_tone = is_valid_syllable(
            &self.onset,
            self.d_bar,
            &self.vowels,
            &self.coda,
            Tone::Sac,
            true,
        );
        let marked_nucleus =
            self.vowels.len() >= 2 && self.vowels.iter().any(|v| v.shape != VowelShape::Plain);
        with_tone && (self.d_bar || marked_nucleus)
    }

    fn finish_word(&mut self, delim: Option<char>) -> KeyOutput {
        let raw_str: String = self.raw.iter().collect();
        let lower_raw = raw_str.to_ascii_lowercase();
        let on_screen = self.displayed.clone();
        let final_text = self.resolve_word(&raw_str, &lower_raw);

        // Vietnamese form offered by Right Shift when the word ends up as raw keys.
        let vi_form = if self.restored_raw {
            self.active_vi_candidate.clone()
        } else if self.transformed {
            Some(self.render_syllable())
        } else {
            None
        };
        let shows_vietnamese = self.transformed && !self.restored_raw && final_text != raw_str;
        let was_auto_restored = self.restored_raw || (self.transformed && !shows_vietnamese);

        self.last_committed = match vi_form {
            Some(vi_form) if vi_form != raw_str => Some(FlipSnapshot {
                vi_form,
                raw_form: raw_str.clone(),
                currently_raw: !shows_vietnamese,
                trailing_delim: delim,
            }),
            _ => None,
        };

        let previous = self.revisable.take();
        let is_opening_guess = shows_vietnamese
            && !self.context.vietnamese_seen()
            && matches!(classify(&lower_raw), Some(c) if c != Collision::English)
            && !self.is_personal_vietnamese(&lower_raw);
        // `this guy`: a homograph is enough after `this`, `thí` is hardly ever used on its own.
        let after_this =
            matches!(&previous, Some(prev) if prev.raw.eq_ignore_ascii_case("this"));
        let word_is_english = !shows_vietnamese
            && (was_auto_restored
                || is_strong_english_cue(&lower_raw)
                || (after_this && is_english_homograph(&lower_raw))
                || !is_valid_unaccented_vn_syllable(&lower_raw));

        let mut out = match (&previous, word_is_english) {
            // `This ` was shown as `Thí `, then `is` follows: the sentence is English after all.
            // Other words need a grammar word as proof (`mã code`, `cả team` are normal Vietnamese).
            (Some(prev), true)
                if is_strong_english_cue(&prev.raw.to_ascii_lowercase())
                    || (is_strong_english_cue(&lower_raw)
                        && !is_valid_unaccented_vn_syllable(&lower_raw)) =>
            {
                self.context.reset();
                self.context
                    .record_word(&prev.raw.to_ascii_lowercase(), true, false);
                diff_replace_with_suffix(
                    &format!("{}{}{}", prev.screen, prev.delim, on_screen),
                    &format!("{}{}{}", prev.raw, prev.delim, final_text),
                    delim,
                )
            }
            _ if final_text != on_screen => {
                diff_replace_with_suffix(&on_screen, &final_text, delim)
            }
            _ => KeyOutput::PassThrough,
        };
        if delim.is_none() && matches!(&out, KeyOutput::Replace { backspaces: 0, text } if text.is_empty()) {
            out = KeyOutput::PassThrough;
        }

        if let (true, Some(delim @ (' ' | '.'))) = (is_opening_guess, delim) {
            self.revisable = Some(Revisable {
                raw: raw_str.clone(),
                screen: final_text.clone(),
                delim,
            });
        }

        self.context
            .record_word(&lower_raw, was_auto_restored, shows_vietnamese);
        if let Some(ch) = delim {
            self.context.after_word_delimiter(ch);
        }

        let reopen = if self.token_guard.raw_mode || (self.restored_raw && final_text != raw_str) {
            None
        } else {
            let became_raw = !self.restored_raw && self.transformed && !shows_vietnamese;
            Some(ReopenInfo {
                raw: self.raw.clone(),
                screen: final_text,
                restored_raw: became_raw || self.restored_raw,
                active_vi_candidate: if became_raw {
                    None
                } else {
                    self.active_vi_candidate.clone()
                },
            })
        };

        self.reset_word();
        self.reopen = reopen;
        out
    }

    pub fn process_char(&mut self, ch: char) -> KeyOutput {
        self.process_char_internal(ch, true)
    }

    fn process_char_internal(&mut self, ch: char, allow_bilingual: bool) -> KeyOutput {
        // Delimiters or punctuation
        if !ch.is_ascii_alphanumeric() {
            return self.handle_delimiter(ch);
        }

        // Starting a new word invalidates any previous committed word flip target.
        self.last_committed = None;
        self.reopen = None;

        let is_first = self.raw.is_empty();
        if self.raw.len() >= 24 {
            // Safety cap for abnormally long tokens
            self.raw.push(ch);
            self.displayed.push(ch);
            self.token_guard.raw_mode = true;
            return KeyOutput::PassThrough;
        }

        self.raw.push(ch);
        let prev_displayed = self.displayed.clone();

        if self.resume_pending {
            self.resume_pending = false;
            if self.restored_raw
                && !self.token_guard.raw_mode
                && self.try_resume_syllable(self.raw.len() - 1)
            {
                // Remaining keys are a valid Vietnamese prefix again: type on as Vietnamese.
                // `displayed` still holds the raw text that is on screen, so the diff stays exact.
                self.restored_raw = false;
            }
        }

        if let Some(out) = self.try_price_suffix(ch) {
            return out;
        }

        if self.token_guard.observe_char(ch, is_first) || self.restored_raw {
            let raw_str: String = self.raw.iter().collect();
            self.displayed = raw_str.clone();
            if self.transformed && !self.restored_raw {
                self.restored_raw = true;
                self.transformed = false;
                return diff_replace_with_suffix(&prev_displayed, &raw_str[..raw_str.len() - ch.len_utf8()], Some(ch));
            }
            return KeyOutput::PassThrough;
        }

        // In Telex/SimpleTelex, digits break a Vietnamese word into a raw/alphanumeric token.
        if self.config.method != InputMethod::Vni && ch.is_ascii_digit() {
            let raw_str: String = self.raw.iter().collect();
            self.displayed = raw_str.clone();
            self.token_guard.raw_mode = true;
            if self.transformed {
                self.restored_raw = true;
                self.transformed = false;
                let prefix_len = raw_str.len() - ch.len_utf8();
                return diff_replace_with_suffix(&prev_displayed, &raw_str[..prefix_len], Some(ch));
            }
            return KeyOutput::PassThrough;
        }

        let lower = ch.to_ascii_lowercase();
        let is_upper = ch.is_ascii_uppercase();

        let applied_or_literal = self.apply_key(lower, is_upper);

        if !applied_or_literal {
            // Incompatible key broke Vietnamese syllable structure.
            if !(allow_bilingual && self.config.bilingual_auto_restore) {
                // Vietnamese-only mode never falls back to the raw keys: undo what this key undid
                // (`ass` -> `as`) or add it literally, then leave the rest of the word alone.
                let mut text = self.render_syllable();
                if text.chars().count() <= prev_displayed.chars().count() {
                    text.push(ch);
                }
                self.raw = text.chars().collect();
                self.displayed = text;
                self.restored_raw = true;
                self.transformed = false;
                if self.displayed == format!("{prev_displayed}{ch}") {
                    return KeyOutput::PassThrough;
                }
                return diff_replace(&prev_displayed, &self.displayed);
            }
            let raw_str: String = self.raw.iter().collect();
            self.displayed = raw_str.clone();
            {
                self.restored_raw = true;
                let was_transformed = self.transformed;
                self.transformed = false;
                if was_transformed {
                    let prefix_len = raw_str.len() - ch.len_utf8();
                    return diff_replace_with_suffix(
                        &prev_displayed,
                        &raw_str[..prefix_len],
                        Some(ch),
                    );
                }
            }
            return KeyOutput::PassThrough;
        }

        let rendered = self.render_syllable();

        // Check partial phonotactics if bilingual auto-restore is active.
        if allow_bilingual
            && self.config.bilingual_auto_restore
            && !is_valid_syllable(
                &self.onset,
                self.d_bar,
                &self.vowels,
                &self.coda,
                self.tone,
                false,
            )
        {
            let raw_str: String = self.raw.iter().collect();
            self.displayed = raw_str.clone();
            self.restored_raw = true;
            let was_transformed = self.transformed;
            self.transformed = false;
            if was_transformed {
                let prefix_len = raw_str.len() - ch.len_utf8();
                return diff_replace_with_suffix(
                    &prev_displayed,
                    &raw_str[..prefix_len],
                    Some(ch),
                );
            }
            return KeyOutput::PassThrough;
        }

        self.displayed = rendered.clone();
        let raw_str: String = self.raw.iter().collect();
        self.transformed = self.displayed != raw_str;

        // Immediate auto-restore for unambiguous `-st` English words (e.g. `rust`, `test`, `list`)
        // so they don't wait for Space and never flicker as `rút`/`tét` at end-of-input.
        if allow_bilingual
            && self.config.bilingual_auto_restore
            && self.config.auto_restore_st_words
            && self.transformed
            && self.config.method != InputMethod::Vni
        {
            let lower_raw = raw_str.to_ascii_lowercase();
            if lower_raw.ends_with("st")
                && is_english_st_word(&lower_raw)
                && !self.is_personal_vietnamese(&lower_raw)
            {
                self.active_vi_candidate = Some(self.displayed.clone());
                self.displayed = raw_str.clone();
                self.restored_raw = true;
                self.transformed = false;
                let prefix_len = raw_str.len() - ch.len_utf8();
                return diff_replace_with_suffix(
                    &prev_displayed,
                    &raw_str[..prefix_len],
                    Some(ch),
                );
            }
        }

        if self.displayed == format!("{}{}", prev_displayed, ch) {
            KeyOutput::PassThrough
        } else {
            diff_replace(&prev_displayed, &self.displayed)
        }
    }

    /// `5000dd` -> `5000đ` (VNI: `5000d9`). Telex digits are otherwise plain text.
    fn try_price_suffix(&mut self, ch: char) -> Option<KeyOutput> {
        let marker = if self.config.method == InputMethod::Vni {
            '9'
        } else {
            'd'
        };
        let n = self.raw.len();
        if ch.to_ascii_lowercase() != marker
            || n < 3
            || !self.raw[n - 2].eq_ignore_ascii_case(&'d')
            || !self.raw[..n - 2].iter().all(char::is_ascii_digit)
        {
            return None;
        }
        let d = compose_d(true, self.raw[n - 2].is_ascii_uppercase());
        self.raw.truncate(n - 2);
        self.raw.push(d);
        self.displayed = self.raw.iter().collect();
        self.token_guard.raw_mode = true;
        self.restored_raw = true;
        Some(KeyOutput::Replace {
            backspaces: 1,
            text: d.to_string(),
        })
    }

    fn is_partial_valid(&self) -> bool {
        is_valid_syllable(
            &self.onset,
            self.d_bar,
            &self.vowels,
            &self.coda,
            self.tone,
            false,
        )
    }

    /// `ua` and `uu` take the horn on the first `u` (`chuaw` -> `chưa`, `cuuw` -> `cưu`);
    /// `uă` and `uư` do not exist in Vietnamese.
    fn try_horn_leading_u(&mut self) -> Option<bool> {
        if self.vowels.len() != 2
            || !self.coda.is_empty()
            || self.vowels[0].base != BaseVowel::U
            || !matches!(self.vowels[1].base, BaseVowel::A | BaseVowel::U)
            || self.vowels[1].shape != VowelShape::Plain
        {
            return None;
        }
        let was_plain = self.vowels[0].shape == VowelShape::Plain;
        self.vowels[0].shape = if was_plain {
            VowelShape::Horn
        } else {
            VowelShape::Plain
        };
        Some(was_plain)
    }

    fn apply_key(&mut self, lower: char, is_upper: bool) -> bool {
        match self.config.method {
            InputMethod::SimpleTelex => self.apply_telex_key(lower, is_upper, true),
            InputMethod::Telex => self.apply_telex_key(lower, is_upper, false),
            InputMethod::Vni => self.apply_vni_key(lower, is_upper),
        }
    }

    fn apply_telex_key(&mut self, lower: char, is_upper: bool, simple_telex: bool) -> bool {
        // 1. Tone keys: s, f, r, x, j, z
        if let Some(target_tone) = telex_tone_key(lower) {
            if !self.vowels.is_empty() {
                if self.tone == target_tone {
                    // Double tone key undoes tone and inserts literal key (e.g. `ass` -> `as`)
                    self.tone = Tone::None;
                    return self.append_literal(lower, is_upper);
                }
                if target_tone == Tone::None {
                    if self.tone != Tone::None {
                        self.tone = Tone::None;
                        return true;
                    }
                    // 'z' with no tone is a non-Vietnamese literal letter -> break to raw
                    return false;
                }
                if is_stop_coda(&self.coda)
                    && matches!(target_tone, Tone::Huyen | Tone::Hoi | Tone::Nga)
                {
                    // Stop coda cannot take huyền/hỏi/ngã (e.g. `hocf` is invalid VN)
                    return false;
                }
                self.tone = target_tone;
                return true;
            }
        }

        // 2. `dd` -> `đ` (including delayed `d`, e.g. `dangd` -> `đang`, undo on `ddd`)
        if lower == 'd' && self.onset == "d" {
            if !self.d_bar {
                self.d_bar = true;
                return true;
            } else {
                // `ddd` -> undo `đ` and treat as broken (`dd` + `d`)
                self.d_bar = false;
                return false;
            }
        }

        // 3. Circumflex keys (`a`, `e`, `o`) when matching vowel exists
        if matches!(lower, 'a' | 'e' | 'o') && !self.vowels.is_empty() {
            let target_base = ascii_to_base_vowel(lower).unwrap();
            if let Some(idx) = self.find_vowel_index(target_base) {
                let current_shape = self.vowels[idx].shape;
                if current_shape == VowelShape::Plain {
                    self.vowels[idx].shape = VowelShape::Circumflex;
                    if self.coda.is_empty() && self.vowels.len() == 2 && !self.is_partial_valid() {
                        // `ngoe` + `o` is `ngoeo`, not `ngôe`.
                        self.vowels[idx].shape = VowelShape::Plain;
                        self.vowels.push(VowelSlot::new(target_base, VowelShape::Plain, is_upper));
                        if self.is_partial_valid() {
                            return true;
                        }
                        self.vowels.pop();
                        self.vowels[idx].shape = VowelShape::Circumflex;
                    }
                    return true;
                } else if current_shape == VowelShape::Circumflex {
                    // Double circumflex key undoes circumflex and appends literal (e.g. `aaa` -> `aa`)
                    self.vowels[idx].shape = VowelShape::Plain;
                    return self.append_literal(lower, is_upper);
                } else if (target_base == BaseVowel::A && current_shape == VowelShape::Breve)
                    || (target_base == BaseVowel::O && current_shape == VowelShape::Horn)
                {
                    self.vowels[idx].shape = VowelShape::Circumflex;
                    return true;
                }
            }
        }

        // 4. `w` key (Breve `ă`, Horn `ơ`, `ư`, `ươ`)
        if lower == 'w' {
            if self.try_apply_w(simple_telex, is_upper) {
                return true;
            }
            if simple_telex {
                // Simple Telex: standalone `w` stays literal `w` without flicker
                return self.append_literal('w', is_upper);
            }
            return false;
        }

        // 5. Normal letter append (onset, vowel, or coda)
        self.append_literal(lower, is_upper)
    }

    fn apply_vni_key(&mut self, lower: char, is_upper: bool) -> bool {
        // Tone digits: 1..5, 0 to clear tone
        let tone_opt = match lower {
            '1' => Some(Tone::Sac),
            '2' => Some(Tone::Huyen),
            '3' => Some(Tone::Hoi),
            '4' => Some(Tone::Nga),
            '5' => Some(Tone::Nang),
            '0' => Some(Tone::None),
            _ => None,
        };
        if let Some(target_tone) = tone_opt {
            if !self.vowels.is_empty() {
                if target_tone == Tone::None {
                    if self.tone != Tone::None {
                        self.tone = Tone::None;
                        return true;
                    }
                    return false;
                }
                if self.tone == target_tone {
                    self.tone = Tone::None;
                    return false; // VNI double-digit restores raw digit
                }
                if is_stop_coda(&self.coda)
                    && matches!(target_tone, Tone::Huyen | Tone::Hoi | Tone::Nga)
                {
                    return false;
                }
                self.tone = target_tone;
                return true;
            }
            return false;
        }

        // Shape digits: 6 (^), 7 (horn), 8 (breve), 9 (đ)
        match lower {
            '6' => {
                // Circumflex on a, e, or o
                for i in (0..self.vowels.len()).rev() {
                    let b = self.vowels[i].base;
                    if shape_allowed_for(b, VowelShape::Circumflex) {
                        if self.vowels[i].shape == VowelShape::Plain {
                            self.vowels[i].shape = VowelShape::Circumflex;
                            return true;
                        } else if self.vowels[i].shape == VowelShape::Circumflex {
                            self.vowels[i].shape = VowelShape::Plain;
                            return false;
                        }
                    }
                }
                return false;
            }
            '7' => {
                if self.try_apply_horn() {
                    return true;
                }
                return false;
            }
            '8' => {
                if let Some(idx) = self.find_vowel_index(BaseVowel::A) {
                    if self.vowels[idx].shape == VowelShape::Plain {
                        self.vowels[idx].shape = VowelShape::Breve;
                        return true;
                    } else if self.vowels[idx].shape == VowelShape::Breve {
                        self.vowels[idx].shape = VowelShape::Plain;
                        return false;
                    }
                }
                return false;
            }
            '9' => {
                if self.onset == "d" {
                    if !self.d_bar {
                        self.d_bar = true;
                        return true;
                    } else {
                        self.d_bar = false;
                        return false;
                    }
                }
                return false;
            }
            _ => {}
        }

        if lower.is_ascii_digit() {
            return false;
        }

        self.append_literal(lower, is_upper)
    }

    fn try_apply_w(&mut self, simple_telex: bool, is_upper: bool) -> bool {
        // Check `uo` compound -> `ươ` or `uơ` first
        if self.vowels.len() >= 2 {
            for i in 0..(self.vowels.len() - 1) {
                if self.vowels[i].base == BaseVowel::U && self.vowels[i + 1].base == BaseVowel::O {
                    match (self.vowels[i].shape, self.vowels[i + 1].shape) {
                        (VowelShape::Plain, VowelShape::Plain) => {
                            if self.coda.is_empty() && self.vowels.len() == 2 {
                                self.vowels[i + 1].shape = VowelShape::Horn;
                            } else {
                                self.vowels[i].shape = VowelShape::Horn;
                                self.vowels[i + 1].shape = VowelShape::Horn;
                            }
                            return true;
                        }
                        (VowelShape::Horn, VowelShape::Plain) => {
                            self.vowels[i + 1].shape = VowelShape::Horn;
                            return true;
                        }
                        (VowelShape::Plain, VowelShape::Horn) => {
                            self.vowels[i + 1].shape = VowelShape::Plain;
                            return false;
                        }
                        (VowelShape::Horn, VowelShape::Horn) => {
                            self.vowels[i].shape = VowelShape::Plain;
                            self.vowels[i + 1].shape = VowelShape::Plain;
                            return false;
                        }
                        _ => {}
                    }
                }
            }
        }

        if let Some(applied) = self.try_horn_leading_u() {
            return applied;
        }

        // Check `o` or `u` for horn, or `a` for breve (`ă`)
        for i in (0..self.vowels.len()).rev() {
            match self.vowels[i].base {
                BaseVowel::O => match self.vowels[i].shape {
                    VowelShape::Plain | VowelShape::Circumflex => {
                        self.vowels[i].shape = VowelShape::Horn;
                        return true;
                    }
                    VowelShape::Horn => {
                        self.vowels[i].shape = VowelShape::Plain;
                        return false;
                    }
                    _ => {}
                },
                BaseVowel::U => {
                    if self.vowels[i].shape == VowelShape::Plain {
                        self.vowels[i].shape = VowelShape::Horn;
                        return true;
                    } else if self.vowels[i].shape == VowelShape::Horn {
                        self.vowels[i].shape = VowelShape::Plain;
                        return false;
                    }
                }
                BaseVowel::A => match self.vowels[i].shape {
                    VowelShape::Plain | VowelShape::Circumflex => {
                        self.vowels[i].shape = VowelShape::Breve;
                        return true;
                    }
                    VowelShape::Breve => {
                        self.vowels[i].shape = VowelShape::Plain;
                        return false;
                    }
                    _ => {}
                },
                _ => {}
            }
        }

        // Full Telex standalone `w` -> `ư` when no `a/o/u` present (and `gi` + `w` -> `giư`)
        if !simple_telex && self.coda.is_empty() {
            if self.onset == "g"
                && self.vowels.len() == 1
                && self.vowels[0].base == BaseVowel::I
                && self.vowels[0].shape == VowelShape::Plain
            {
                let i_upper = self.vowels[0].is_upper;
                self.vowels.clear();
                self.onset.push('i');
                self.onset_cases.push(i_upper);
                self.vowels
                    .push(VowelSlot::new(BaseVowel::U, VowelShape::Horn, is_upper));
                return true;
            }
            if self.vowels.is_empty() {
                self.vowels
                    .push(VowelSlot::new(BaseVowel::U, VowelShape::Horn, is_upper));
                return true;
            }
        }
        false
    }

    fn try_apply_horn(&mut self) -> bool {
        if self.vowels.len() >= 2 {
            for i in 0..(self.vowels.len() - 1) {
                if self.vowels[i].base == BaseVowel::U && self.vowels[i + 1].base == BaseVowel::O {
                    match (self.vowels[i].shape, self.vowels[i + 1].shape) {
                        (VowelShape::Plain, VowelShape::Plain) => {
                            if self.coda.is_empty() && self.vowels.len() == 2 {
                                self.vowels[i + 1].shape = VowelShape::Horn;
                            } else {
                                self.vowels[i].shape = VowelShape::Horn;
                                self.vowels[i + 1].shape = VowelShape::Horn;
                            }
                            return true;
                        }
                        (VowelShape::Horn, VowelShape::Plain) => {
                            self.vowels[i + 1].shape = VowelShape::Horn;
                            return true;
                        }
                        (VowelShape::Plain, VowelShape::Horn) => {
                            self.vowels[i + 1].shape = VowelShape::Plain;
                            return false;
                        }
                        (VowelShape::Horn, VowelShape::Horn) => {
                            self.vowels[i].shape = VowelShape::Plain;
                            self.vowels[i + 1].shape = VowelShape::Plain;
                            return false;
                        }
                        _ => {}
                    }
                }
            }
        }
        if let Some(applied) = self.try_horn_leading_u() {
            return applied;
        }
        for i in (0..self.vowels.len()).rev() {
            if matches!(self.vowels[i].base, BaseVowel::O | BaseVowel::U) {
                if self.vowels[i].shape == VowelShape::Plain {
                    self.vowels[i].shape = VowelShape::Horn;
                    return true;
                } else if self.vowels[i].shape == VowelShape::Horn {
                    self.vowels[i].shape = VowelShape::Plain;
                    return false;
                }
            }
        }
        false
    }

    fn promote_uo_horn(&mut self) {
        if self.vowels.len() >= 2
            && self.vowels[0].base == BaseVowel::U
            && self.vowels[1].base == BaseVowel::O
        {
            let s0 = self.vowels[0].shape;
            let s1 = self.vowels[1].shape;
            if (s0 == VowelShape::Horn && s1 == VowelShape::Plain)
                || (s0 == VowelShape::Plain && s1 == VowelShape::Horn)
            {
                self.vowels[0].shape = VowelShape::Horn;
                self.vowels[1].shape = VowelShape::Horn;
            }
        }
    }

    fn find_vowel_index(&self, base: BaseVowel) -> Option<usize> {
        self.vowels.iter().rposition(|v| v.base == base)
    }

    fn append_literal(&mut self, lower: char, is_upper: bool) -> bool {
        if let Some(base) = ascii_to_base_vowel(lower) {
            if !self.coda.is_empty() {
                // Vowel after a coda breaks Vietnamese syllable structure (e.g. `note`, `make`, `code`).
                return false;
            }
            // Promote `g` + `[I]` -> `gi` onset when a subsequent vowel arrives (`gia`, `giếng`, `giờ`).
            if self.onset == "g"
                && self.vowels.len() == 1
                && self.vowels[0].base == BaseVowel::I
                && self.vowels[0].shape == VowelShape::Plain
            {
                let i_upper = self.vowels[0].is_upper;
                self.vowels.clear();
                self.onset.push('i');
                self.onset_cases.push(i_upper);
            }
            // Promote `q` + `u` -> `qu` onset.
            if self.onset == "q" && self.vowels.is_empty() && base == BaseVowel::U {
                self.onset.push('u');
                self.onset_cases.push(is_upper);
                return true;
            }
            if self.onset == "q" && base != BaseVowel::U {
                return false;
            }
            if self.vowels.len() >= 3 {
                return false;
            }
            self.vowels
                .push(VowelSlot::new(base, VowelShape::Plain, is_upper));
            if self.vowels.len() >= 3 {
                self.promote_uo_horn();
            }
            return true;
        }

        // Consonant
        if self.vowels.is_empty() {
            // Part of onset
            if self.onset == "q" {
                return false; // `q` must be followed by `u`
            }
            self.onset.push(lower);
            self.onset_cases.push(is_upper);
            return is_valid_onset_prefix(&self.onset, self.d_bar);
        }

        // Part of coda
        self.coda.push(lower);
        self.coda_cases.push(is_upper);
        self.promote_uo_horn();
        is_valid_coda(&self.coda)
    }

    fn tone_target_index(&self) -> Option<usize> {
        let len = self.vowels.len();
        if len == 0 {
            return None;
        }
        if len == 1 {
            return Some(0);
        }

        // Priority 1: If there is a modified vowel (`â`, `ê`, `ô`, `ă`, `ơ`, `ư`),
        // prefer the last modified vowel (`ươ` -> `ơ` at index 1; `uôi` -> `ô` at index 1).
        if let Some(pos) = self
            .vowels
            .iter()
            .rposition(|v| v.shape != VowelShape::Plain)
        {
            return Some(pos);
        }

        // Priority 2: 3 plain vowels -> middle vowel (e.g. `oai` -> `a`, `uyu` -> `y`)
        if len == 3 {
            return Some(1);
        }

        // Priority 3: 2 plain vowels
        if !self.coda.is_empty() {
            // Closed syllable: tone always goes on the second vowel (`hoàn`, `toán`, `huỳnh`, `xoong`)
            return Some(1);
        }

        // Open 2-vowel syllable: Modern (`hòa`, `thủy`, `khỏe`) vs Classic (`hoà`, `thuỷ`, `khoẻ`)
        let is_medial_oa_oe_uy = matches!(
            (self.vowels[0].base, self.vowels[1].base),
            (BaseVowel::O, BaseVowel::A)
                | (BaseVowel::O, BaseVowel::E)
                | (BaseVowel::U, BaseVowel::Y)
        );
        if is_medial_oa_oe_uy {
            match self.config.tone_rule {
                ToneRule::Modern => Some(0),
                ToneRule::Classic => Some(1),
            }
        } else {
            // `ai`, `ao`, `au`, `ay`, `eo`, `ia`, `iu`, `oi`, `ua`, `ui`, `ưa` -> first vowel
            Some(0)
        }
    }

    fn render_syllable(&self) -> String {
        let mut out = String::with_capacity(self.onset.len() + self.vowels.len() * 3 + self.coda.len());

        for (i, ch) in self.onset.chars().enumerate() {
            let is_upper = self.onset_cases.get(i).copied().unwrap_or(false);
            if i == 0 && ch == 'd' {
                out.push(compose_d(self.d_bar, is_upper));
            } else if is_upper {
                out.push(ch.to_ascii_uppercase());
            } else {
                out.push(ch);
            }
        }

        let tone_idx = self.tone_target_index();
        for (i, slot) in self.vowels.iter().enumerate() {
            let t = if Some(i) == tone_idx {
                self.tone
            } else {
                Tone::None
            };
            out.push(slot.to_char(t));
        }

        for (i, ch) in self.coda.chars().enumerate() {
            let is_upper = self.coda_cases.get(i).copied().unwrap_or(false);
            if is_upper {
                out.push(ch.to_ascii_uppercase());
            } else {
                out.push(ch);
            }
        }

        out
    }

    /// Convenience helper for CLI testing and unit tests: feeds an entire input string
    /// and returns the exact rendered output as a Windows editor would receive it.
    pub fn process_str(&mut self, input: &str) -> String {
        let mut buf = String::with_capacity(input.len() * 2);
        for ch in input.chars() {
            if ch == '\x08' {
                self.handle_backspace();
                buf.pop();
                continue;
            }
            match self.process_char(ch) {
                KeyOutput::PassThrough => buf.push(ch),
                KeyOutput::Replace { backspaces, text } => {
                    for _ in 0..backspaces {
                        buf.pop();
                    }
                    buf.push_str(&text);
                }
            }
        }
        buf
    }
}

fn telex_tone_key(lower: char) -> Option<Tone> {
    match lower {
        's' => Some(Tone::Sac),
        'f' => Some(Tone::Huyen),
        'r' => Some(Tone::Hoi),
        'x' => Some(Tone::Nga),
        'j' => Some(Tone::Nang),
        'z' => Some(Tone::None),
        _ => None,
    }
}

/// `this` for `thiss`, `now` for `noww`: the word without its doubled Telex key.
fn collapse_escaped_key(lower_raw: &str, method: InputMethod) -> Option<&str> {
    let b = lower_raw.as_bytes();
    let n = b.len();
    if method == InputMethod::Vni || n < 3 || b[n - 1] != b[n - 2] {
        return None;
    }
    let is_vowel_key = matches!(b[n - 1], b'a' | b'e' | b'o');
    let is_escape = matches!(b[n - 1], b's' | b'f' | b'r' | b'x' | b'j' | b'w')
        || (is_vowel_key && b[n - 3] == b[n - 1]);
    is_escape.then(|| &lower_raw[..n - 1])
}

fn diff_replace(old: &str, new: &str) -> KeyOutput {
    diff_replace_with_suffix(old, new, None)
}

fn diff_replace_with_suffix(old: &str, new: &str, suffix: Option<char>) -> KeyOutput {
    let mut old_chars = old.chars();
    let mut new_chars = new.chars();
    let mut common_chars = 0usize;

    loop {
        match (old_chars.next(), new_chars.next()) {
            (Some(a), Some(b)) if a == b => common_chars += 1,
            _ => break,
        }
    }

    let old_total_chars = old.chars().count();
    let backspaces = old_total_chars - common_chars;
    let mut text: String = new.chars().skip(common_chars).collect();
    if let Some(ch) = suffix {
        text.push(ch);
    }

    if backspaces == 0 && text.is_empty() {
        KeyOutput::PassThrough
    } else {
        KeyOutput::Replace { backspaces, text }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(screen: &mut String, out: KeyOutput, typed: Option<char>) {
        match out {
            KeyOutput::PassThrough => screen.extend(typed),
            KeyOutput::Replace { backspaces, text } => {
                for _ in 0..backspaces {
                    assert!(screen.pop().is_some(), "deleted past the start of the text");
                }
                screen.push_str(&text);
            }
        }
    }

    /// Whatever is typed, deleted or flipped, the engine must know exactly what is on screen;
    /// otherwise its next edit eats or leaves behind characters.
    #[test]
    fn engine_never_loses_track_of_the_screen() {
        const KEYS: &[u8] = b"aaaeeeooouuuiiywwddsfrxjzcghnntmpklvbqDATO  .,-'5169\x08\x08\x08\x08\x01";
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        for round in 0..12_000u32 {
            let mut eng = Engine::new(EngineConfig {
                method: [InputMethod::SimpleTelex, InputMethod::Telex, InputMethod::Vni]
                    [round as usize % 3],
                tone_rule: [ToneRule::Modern, ToneRule::Classic][round as usize / 3 % 2],
                bilingual_auto_restore: round / 6 % 3 != 0,
                ..EngineConfig::default()
            });
            let mut screen = String::new();
            let mut log = String::new();
            for _ in 0..30 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let key = KEYS[(seed >> 20) as usize % KEYS.len()] as char;
                log.push(key);
                match key {
                    '\x08' => {
                        eng.handle_backspace();
                        screen.pop();
                    }
                    '\x01' => apply(&mut screen, eng.flip_last_word(), None),
                    _ => apply(&mut screen, eng.process_char(key), Some(key)),
                }
                assert!(
                    screen.ends_with(&eng.displayed),
                    "{log:?}: screen {screen:?}, engine {:?}",
                    eng.displayed
                );
            }
            apply(&mut screen, eng.commit_before_control_key(), None);
        }
    }
}
