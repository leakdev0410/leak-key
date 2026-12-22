use crate::vn_chars::{ascii_to_base_vowel, BaseVowel, Tone, VowelShape, VowelSlot};

const VALID_ONSETS: &[&str] = &[
    "", "b", "c", "ch", "d", "g", "gh", "gi", "h", "k", "kh", "l", "m", "n", "ng", "ngh", "nh",
    "p", "ph", "qu", "r", "s", "t", "th", "tr", "v", "x",
];

/// `k` only closes the highland place names `Đắk`, `Lắk`, `Pắk` (checked in `is_valid_syllable`).
const VALID_CODAS: &[&str] = &["", "c", "ch", "k", "m", "n", "ng", "nh", "p", "t"];

/// Chat/official abbreviations written with a real `đ`: `đc`, `đt`, `đk`, `ĐH`, `ĐHQG`...
/// `DDR`, `DDL`, `DDS`, `DDP` are technical acronyms and stay ASCII.
fn is_d_bar_abbreviation(onset: &str) -> bool {
    let b = onset.as_bytes();
    b.len() >= 2
        && b.len() <= 8
        && b[0] == b'd'
        && !matches!(b[1], b'd' | b'l' | b'p' | b'r' | b's')
        && b[1..]
            .iter()
            .all(|&c| c.is_ascii_lowercase() && ascii_to_base_vowel(c as char).is_none())
}

pub fn is_valid_onset_prefix(onset: &str, d_bar: bool) -> bool {
    if d_bar && onset != "d" {
        return is_d_bar_abbreviation(onset);
    }
    if onset == "q" {
        // 'q' is valid mid-word while waiting for 'u'
        return true;
    }
    VALID_ONSETS.contains(&onset)
}

pub fn is_valid_coda(coda: &str) -> bool {
    VALID_CODAS.contains(&coda)
}

pub fn is_stop_coda(coda: &str) -> bool {
    matches!(coda, "c" | "ch" | "k" | "p" | "t")
}

/// Checks if a syllable is structurally valid Vietnamese during typing (partial)
/// or upon commit (`complete == true`).
pub fn is_valid_syllable(
    onset: &str,
    d_bar: bool,
    vowels: &[VowelSlot],
    coda: &str,
    tone: Tone,
    complete: bool,
) -> bool {
    if d_bar && vowels.is_empty() {
        // `đ` on its own (currency, shorthand) or an abbreviation such as `đc`.
        return coda.is_empty() && is_valid_onset_prefix(onset, true);
    }
    if d_bar && onset != "d" {
        return false;
    }
    if complete && onset == "q" {
        return false;
    }
    if !is_valid_onset_prefix(onset, d_bar) {
        return false;
    }
    if !is_valid_coda(coda) {
        return false;
    }
    if vowels.is_empty() {
        return !complete;
    }

    if coda == "k" {
        let v = vowels[0];
        return matches!(onset, "d" | "l" | "p")
            && vowels.len() == 1
            && v.base == BaseVowel::A
            && (v.shape == VowelShape::Breve || (v.shape == VowelShape::Plain && !complete))
            && !matches!(tone, Tone::Huyen | Tone::Hoi | Tone::Nga);
    }

    // Stop codas (c, ch, p, t) only allow Sac or Nang in a complete Vietnamese syllable
    // (never Huyen/Hoi/Nga, and never Tone::None at commit).
    if is_stop_coda(coda)
        && (matches!(tone, Tone::Huyen | Tone::Hoi | Tone::Nga)
            || (complete && tone == Tone::None))
    {
        return false;
    }

    // Check orthographic onset-vowel restrictions.
    let first = vowels[0];
    if matches!(onset, "gh" | "ngh")
        && !matches!(first.base, BaseVowel::E | BaseVowel::I)
    {
        return false;
    }
    if onset == "k"
        && matches!(
            first.base,
            BaseVowel::A | BaseVowel::O | BaseVowel::U
        )
    {
        // 'k' only precedes e, ê, i, y in Vietnamese orthography, except `Kông` (Hồng Kông, Mê Kông).
        let is_kong = vowels.len() == 1
            && first.base == BaseVowel::O
            && match first.shape {
                VowelShape::Circumflex if complete => coda == "ng",
                VowelShape::Circumflex | VowelShape::Plain if !complete => {
                    matches!(coda, "" | "n" | "ng")
                }
                _ => false,
            };
        if !is_kong {
            return false;
        }
    }
    if onset == "c"
        && matches!(first.base, BaseVowel::E | BaseVowel::I | BaseVowel::Y)
    {
        return false;
    }
    if onset == "ng" && matches!(first.base, BaseVowel::E | BaseVowel::I) {
        return false;
    }
    if onset == "g" && first.base == BaseVowel::E {
        return false;
    }
    if onset == "p" && vowels.len() == 1 && first.base == BaseVowel::I && coda.is_empty() {
        // 'pi' is rare loanword, allow if no transform or keep allowed
    }
    // `qu` cannot precede `u` or `ư` directly (no `quu`, `quư`, `quô` except `quốc` which is `[O]`? Wait: `quốc` is `qu` + `ô` + `c`!)
    if onset == "qu" && first.base == BaseVowel::U {
        return false;
    }
    // `gi` cannot precede `i` (no `gii`)
    if onset == "gi" && first.base == BaseVowel::I && vowels.len() == 1 {
        return false;
    }

    let has_coda = !coda.is_empty();
    let v_keys: [(BaseVowel, VowelShape); 3] = [
        (first.base, first.shape),
        if vowels.len() > 1 {
            (vowels[1].base, vowels[1].shape)
        } else {
            (BaseVowel::A, VowelShape::Plain)
        },
        if vowels.len() > 2 {
            (vowels[2].base, vowels[2].shape)
        } else {
            (BaseVowel::A, VowelShape::Plain)
        },
    ];

    let valid_vowels = match vowels.len() {
        1 => is_valid_1_vowel(v_keys[0], onset, coda, has_coda, tone, complete),
        2 => is_valid_2_vowels(v_keys[0], v_keys[1], onset, coda, has_coda, tone, complete),
        3 => is_valid_3_vowels(
            v_keys[0], v_keys[1], v_keys[2], has_coda, tone, complete,
        ),
        _ => false,
    };

    if !valid_vowels {
        return false;
    }

    // Specific coda compatibility checks for `ch`, `nh`, `c`, `ng`
    if matches!(coda, "ch" | "nh") {
        let last = vowels[vowels.len() - 1];
        let valid_palatal = matches!(
            (last.base, last.shape),
            (BaseVowel::A, VowelShape::Plain)
                | (BaseVowel::E, VowelShape::Circumflex)
                | (BaseVowel::I, VowelShape::Plain)
                | (BaseVowel::Y, VowelShape::Plain)
        ) || (!complete && (last.base, last.shape) == (BaseVowel::E, VowelShape::Plain));
        if !valid_palatal {
            return false;
        }
    }

    true
}

fn is_valid_1_vowel(
    v: (BaseVowel, VowelShape),
    onset: &str,
    _coda: &str,
    has_coda: bool,
    _tone: Tone,
    complete: bool,
) -> bool {
    use BaseVowel::*;
    use VowelShape::*;

    match v {
        (A, Breve) => has_coda || !complete,
        (A, Circumflex) => has_coda || !complete,
        (Y, Plain) => {
            if has_coda && onset != "qu" && !onset.is_empty() {
                // `huỳnh` has `uy`, `quỳnh`/`quýt` has onset `qu` + `y` + coda.
                // Words like `lịch` use `i`, not `y`. `být`/`myt` are English!
                false
            } else {
                true
            }
        }
        (A, Plain)
        | (E, Plain)
        | (E, Circumflex)
        | (I, Plain)
        | (O, Plain)
        | (O, Circumflex)
        | (O, Horn)
        | (U, Plain)
        | (U, Horn) => true,
        _ => false,
    }
}

fn is_valid_2_vowels(
    v1: (BaseVowel, VowelShape),
    v2: (BaseVowel, VowelShape),
    onset: &str,
    coda: &str,
    has_coda: bool,
    _tone: Tone,
    complete: bool,
) -> bool {
    use BaseVowel::*;
    use VowelShape::*;

    match (v1, v2) {
        // Open-only diphthongs (no coda allowed)
        ((A, Plain), (I, Plain))
        | ((A, Plain), (O, Plain))
        | ((A, Plain), (U, Plain))
        | ((A, Circumflex), (U, Plain))
        | ((A, Plain), (Y, Plain))
        | ((A, Circumflex), (Y, Plain))
        | ((E, Plain), (O, Plain))
        | ((E, Circumflex), (U, Plain))
        | ((I, Plain), (A, Plain))
        | ((I, Plain), (U, Plain))
        | ((O, Plain), (I, Plain))
        | ((O, Circumflex), (I, Plain))
        | ((O, Horn), (I, Plain))
        | ((U, Plain), (I, Plain))
        | ((U, Horn), (I, Plain))
        | ((U, Horn), (A, Plain))
        | ((U, Horn), (U, Plain)) => !has_coda,

        // `oa`, `oe`, `uy`, `uê`: valid both open and with coda
        ((O, Plain), (A, Plain)) => {
            if coda == "nh" || coda == "ch" {
                true // hoành, hoạch
            } else {
                true
            }
        }
        ((O, Plain), (E, Plain)) => true,
        ((U, Plain), (Y, Plain)) => true,
        ((U, Plain), (E, Circumflex)) => true,
        ((U, Plain), (O, Horn)) => !has_coda, // huơ
        ((Y, Plain), (A, Plain)) => onset == "kh" && !has_coda, // khuya

        // `uă` is never valid
        ((U, Plain), (A, Breve)) => false,
        // `oă`, `uâ`: require coda when complete (`hoặc`, `xoắn`, `ngoặt`, `băn khoăn`)
        _ => match (v1, v2) {
            ((O, Plain), (A, Breve)) | ((U, Plain), (A, Circumflex)) => has_coda || !complete,

            // `iê`, `yê`, `uô`, `ươ`: require coda when complete (2 vowels)
            ((I, Plain), (E, Circumflex))
            | ((Y, Plain), (E, Circumflex))
            | ((U, Plain), (O, Circumflex))
            | ((U, Horn), (O, Horn)) => has_coda || !complete,

            // Delayed-Telex intermediates (plain `ie`, `ye`, `uo`, `ưo` waiting for circumflex/horn or tone-before-shape)
            ((I, Plain), (E, Plain)) => !complete,
            ((Y, Plain), (E, Plain)) => !complete,
            ((U, Plain), (O, Plain)) => !complete,
            // Delayed horn intermediate `ươ` where `u` got horn before `o`
            ((U, Horn), (O, Plain)) => !complete,
            // `oo` in `xoong`, `boong`, `coóng`, `goòng`
            ((O, Plain), (O, Plain)) => {
                if complete {
                    matches!(coda, "ng" | "c")
                } else {
                    coda.is_empty() || matches!(coda, "n" | "ng" | "c")
                }
            }
            // Free-marking intermediates: `neu` + `e` -> `nêu`, `cuu` + `w` -> `cưu`
            ((E, Plain), (U, Plain)) | ((U, Plain), (U, Plain)) => !complete && !has_coda,
            // `ue` plain mid-word waiting for `ee` (`huế`, `tuệ`)
            ((U, Plain), (E, Plain)) => !complete,
            // `ua` is open (`mua`), but may be `uâ` still waiting for its circumflex (`xuan` + `a`).
            ((U, Plain), (A, Plain)) => !has_coda || (!complete && matches!(coda, "n" | "ng" | "t" | "c")),
            _ => false,
        },
    }
}

fn is_valid_3_vowels(
    v1: (BaseVowel, VowelShape),
    v2: (BaseVowel, VowelShape),
    v3: (BaseVowel, VowelShape),
    has_coda: bool,
    _tone: Tone,
    complete: bool,
) -> bool {
    use BaseVowel::*;
    use VowelShape::*;

    match (v1, v2, v3) {
        // Open triphthongs
        ((I, Plain), (E, Circumflex), (U, Plain))
        | ((Y, Plain), (E, Circumflex), (U, Plain))
        | ((U, Plain), (O, Circumflex), (I, Plain))
        | ((U, Horn), (O, Horn), (I, Plain))
        | ((U, Horn), (O, Horn), (U, Plain))
        | ((O, Plain), (A, Plain), (I, Plain))
        | ((O, Plain), (A, Plain), (Y, Plain))
        | ((O, Plain), (A, Plain), (O, Plain))
        | ((O, Plain), (E, Plain), (O, Plain))
        | ((U, Plain), (A, Circumflex), (Y, Plain))
        | ((U, Plain), (Y, Plain), (A, Plain))
        | ((U, Plain), (Y, Plain), (U, Plain)) => !has_coda,

        // Closed triphthong `uyê` (`khuyên`, `chuyên`, `tuyến`, `duyên`, `nguyên`)
        ((U, Plain), (Y, Plain), (E, Circumflex)) => has_coda || !complete,

        // Delayed Telex triphthong intermediates (`ieu`, `yeu`, `uoi`, `uou`, `uye`, `uay`)
        ((I, Plain), (E, Plain), (U, Plain))
        | ((Y, Plain), (E, Plain), (U, Plain))
        | ((U, Plain), (O, Plain), (I, Plain))
        | ((U, Horn), (O, Plain), (I, Plain))
        | ((U, Plain), (O, Plain), (U, Plain))
        | ((U, Horn), (O, Plain), (U, Plain)) => !complete && !has_coda,

        ((U, Plain), (Y, Plain), (E, Plain)) => !complete,
        ((U, Plain), (A, Plain), (Y, Plain)) => !complete && !has_coda,

        _ => false,
    }
}

/// Returns `true` if `lower_word` (pure ASCII lowercase) is a structurally valid
/// unaccented (thanh ngang) Vietnamese syllable, e.g. `xe`, `ngon`, `xanh`, `trong`, `nhanh`.
/// Stop-coda words (`chat`, `git`, `hot`, `set`, `app`) return `false` because Vietnamese
/// stop codas cannot carry `Tone::None`.
pub fn is_valid_unaccented_vn_syllable(lower_word: &str) -> bool {
    if lower_word.is_empty() || lower_word.len() > 7 {
        return false;
    }
    if !lower_word.bytes().all(|b| b.is_ascii_lowercase()) {
        return false;
    }

    let bytes = lower_word.as_bytes();
    let onset = if lower_word.starts_with("ngh") {
        "ngh"
    } else if bytes.len() >= 2 {
        match &lower_word[..2] {
            "ch" | "gh" | "kh" | "ng" | "nh" | "ph" | "qu" | "th" | "tr" => &lower_word[..2],
            "gi" if bytes.len() >= 3 && ascii_to_base_vowel(bytes[2] as char).is_some() => "gi",
            _ => {
                if ascii_to_base_vowel(bytes[0] as char).is_none() {
                    &lower_word[..1]
                } else {
                    ""
                }
            }
        }
    } else if ascii_to_base_vowel(bytes[0] as char).is_none() {
        &lower_word[..1]
    } else {
        ""
    };

    if !is_valid_onset_prefix(onset, false) {
        return false;
    }

    let rest = &lower_word[onset.len()..];
    let mut vowels = Vec::with_capacity(3);
    let mut vowel_bytes = 0usize;
    for b in rest.bytes() {
        if let Some(base) = ascii_to_base_vowel(b as char) {
            if vowels.len() >= 3 {
                return false;
            }
            vowels.push(VowelSlot::new(base, VowelShape::Plain, false));
            vowel_bytes += 1;
        } else {
            break;
        }
    }

    if vowels.is_empty() {
        return false;
    }

    let coda = &rest[vowel_bytes..];
    if !matches!(coda, "" | "m" | "n" | "ng" | "nh") {
        return false;
    }

    is_valid_syllable(onset, false, &vowels, coda, Tone::None, true)
}
