use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BaseVowel {
    A,
    E,
    I,
    O,
    U,
    Y,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VowelShape {
    Plain,
    Circumflex, // â, ê, ô
    Breve,      // ă
    Horn,       // ơ, ư
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Tone {
    #[default]
    None,
    Sac,   // sắc (')
    Huyen, // huyền (`)
    Hoi,   // hỏi (?)
    Nga,   // ngã (~)
    Nang,  // nặng (.)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VowelSlot {
    pub base: BaseVowel,
    pub shape: VowelShape,
    pub is_upper: bool,
}

impl VowelSlot {
    pub const fn new(base: BaseVowel, shape: VowelShape, is_upper: bool) -> Self {
        Self {
            base,
            shape,
            is_upper,
        }
    }

    pub const fn to_char(self, tone: Tone) -> char {
        compose_vowel(self.base, self.shape, tone, self.is_upper)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum InputMethod {
    #[default]
    SimpleTelex,
    Telex,
    Vni,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ToneRule {
    #[default]
    Modern,  // kiểu mới: hòa, thủy, khỏe (dấu trên nguyên âm đầu)
    Classic, // kiểu cũ: hoà, thuỷ, khoẻ (dấu trên nguyên âm thứ hai)
}

const fn tone_index(tone: Tone) -> usize {
    match tone {
        Tone::None => 0,
        Tone::Sac => 1,
        Tone::Huyen => 2,
        Tone::Hoi => 3,
        Tone::Nga => 4,
        Tone::Nang => 5,
    }
}

pub const fn compose_vowel(
    base: BaseVowel,
    shape: VowelShape,
    tone: Tone,
    is_upper: bool,
) -> char {
    let idx = tone_index(tone);
    let table: [char; 6] = match (base, shape, is_upper) {
        (BaseVowel::A, VowelShape::Plain, false) => ['a', 'á', 'à', 'ả', 'ã', 'ạ'],
        (BaseVowel::A, VowelShape::Plain, true) => ['A', 'Á', 'À', 'Ả', 'Ã', 'Ạ'],
        (BaseVowel::A, VowelShape::Breve, false) => ['ă', 'ắ', 'ằ', 'ẳ', 'ẵ', 'ặ'],
        (BaseVowel::A, VowelShape::Breve, true) => ['Ă', 'Ắ', 'Ằ', 'Ẳ', 'Ẵ', 'Ặ'],
        (BaseVowel::A, VowelShape::Circumflex, false) => ['â', 'ấ', 'ầ', 'ẩ', 'ẫ', 'ậ'],
        (BaseVowel::A, VowelShape::Circumflex, true) => ['Â', 'Ấ', 'Ầ', 'Ẩ', 'Ẫ', 'Ậ'],
        (BaseVowel::A, VowelShape::Horn, false) => ['a', 'á', 'à', 'ả', 'ã', 'ạ'],
        (BaseVowel::A, VowelShape::Horn, true) => ['A', 'Á', 'À', 'Ả', 'Ã', 'Ạ'],

        (BaseVowel::E, VowelShape::Plain, false) => ['e', 'é', 'è', 'ẻ', 'ẽ', 'ẹ'],
        (BaseVowel::E, VowelShape::Plain, true) => ['E', 'É', 'È', 'Ẻ', 'Ẽ', 'Ẹ'],
        (BaseVowel::E, VowelShape::Circumflex, false) => ['ê', 'ế', 'ề', 'ể', 'ễ', 'ệ'],
        (BaseVowel::E, VowelShape::Circumflex, true) => ['Ê', 'Ế', 'Ề', 'Ể', 'Ễ', 'Ệ'],
        (BaseVowel::E, _, false) => ['e', 'é', 'è', 'ẻ', 'ẽ', 'ẹ'],
        (BaseVowel::E, _, true) => ['E', 'É', 'È', 'Ẻ', 'Ẽ', 'Ẹ'],

        (BaseVowel::I, _, false) => ['i', 'í', 'ì', 'ỉ', 'ĩ', 'ị'],
        (BaseVowel::I, _, true) => ['I', 'Í', 'Ì', 'Ỉ', 'Ĩ', 'Ị'],

        (BaseVowel::O, VowelShape::Plain, false) => ['o', 'ó', 'ò', 'ỏ', 'õ', 'ọ'],
        (BaseVowel::O, VowelShape::Plain, true) => ['O', 'Ó', 'Ò', 'Ỏ', 'Õ', 'Ọ'],
        (BaseVowel::O, VowelShape::Circumflex, false) => ['ô', 'ố', 'ồ', 'ổ', 'ỗ', 'ộ'],
        (BaseVowel::O, VowelShape::Circumflex, true) => ['Ô', 'Ố', 'Ồ', 'Ổ', 'Ỗ', 'Ộ'],
        (BaseVowel::O, VowelShape::Horn, false) => ['ơ', 'ớ', 'ờ', 'ở', 'ỡ', 'ợ'],
        (BaseVowel::O, VowelShape::Horn, true) => ['Ơ', 'Ớ', 'Ờ', 'Ở', 'Ỡ', 'Ợ'],
        (BaseVowel::O, VowelShape::Breve, false) => ['o', 'ó', 'ò', 'ỏ', 'õ', 'ọ'],
        (BaseVowel::O, VowelShape::Breve, true) => ['O', 'Ó', 'Ò', 'Ỏ', 'Õ', 'Ọ'],

        (BaseVowel::U, VowelShape::Plain, false) => ['u', 'ú', 'ù', 'ủ', 'ũ', 'ụ'],
        (BaseVowel::U, VowelShape::Plain, true) => ['U', 'Ú', 'Ù', 'Ủ', 'Ũ', 'Ụ'],
        (BaseVowel::U, VowelShape::Horn, false) => ['ư', 'ứ', 'ừ', 'ử', 'ữ', 'ự'],
        (BaseVowel::U, VowelShape::Horn, true) => ['Ư', 'Ứ', 'Ừ', 'Ử', 'Ữ', 'Ự'],
        (BaseVowel::U, _, false) => ['u', 'ú', 'ù', 'ủ', 'ũ', 'ụ'],
        (BaseVowel::U, _, true) => ['U', 'Ú', 'Ù', 'Ủ', 'Ũ', 'Ụ'],

        (BaseVowel::Y, _, false) => ['y', 'ý', 'ỳ', 'ỷ', 'ỹ', 'ỵ'],
        (BaseVowel::Y, _, true) => ['Y', 'Ý', 'Ỳ', 'Ỷ', 'Ỹ', 'Ỵ'],
    };
    table[idx]
}

pub const fn compose_d(is_d_bar: bool, is_upper: bool) -> char {
    match (is_d_bar, is_upper) {
        (false, false) => 'd',
        (false, true) => 'D',
        (true, false) => 'đ',
        (true, true) => 'Đ',
    }
}

pub fn ascii_to_base_vowel(ch: char) -> Option<BaseVowel> {
    match ch.to_ascii_lowercase() {
        'a' => Some(BaseVowel::A),
        'e' => Some(BaseVowel::E),
        'i' => Some(BaseVowel::I),
        'o' => Some(BaseVowel::O),
        'u' => Some(BaseVowel::U),
        'y' => Some(BaseVowel::Y),
        _ => None,
    }
}

pub fn shape_allowed_for(base: BaseVowel, shape: VowelShape) -> bool {
    match (base, shape) {
        (_, VowelShape::Plain) => true,
        (BaseVowel::A | BaseVowel::E | BaseVowel::O, VowelShape::Circumflex) => true,
        (BaseVowel::A, VowelShape::Breve) => true,
        (BaseVowel::O | BaseVowel::U, VowelShape::Horn) => true,
        _ => false,
    }
}
