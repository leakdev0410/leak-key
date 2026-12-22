//! Words whose Telex keys spell both an English word and a well-formed Vietnamese syllable
//! (`of`/`ò`, `sex`/`sẽ`, `theme`/`thêm`), sorted by how likely each reading is.
//!
//! The lists were selected by running common English words through the engine and comparing how
//! common both readings are (word frequencies: the `wordfreq` project), then adjusted by hand.
//! Every list is strictly sorted for `binary_search`; a word appears in only one of the first four.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Collision {
    /// The Vietnamese reading is not a word people write: always English.
    English,
    /// English unless the surrounding text is Vietnamese (`how`/`hơ`, `as`/`á`).
    PreferEnglish,
    /// Vietnamese unless the surrounding text looks English (`max`/`mã`, `this`/`thí`).
    PreferVietnamese,
    /// So common in Vietnamese that a single loanword before it (`team sẽ`) proves nothing.
    MostlyVietnamese,
}

pub fn classify(lower_raw: &str) -> Option<Collision> {
    let has = |list: &[&str]| list.binary_search(&lower_raw).is_ok();
    if has(MOSTLY_VIETNAMESE) {
        Some(Collision::MostlyVietnamese)
    } else if has(PREFER_VIETNAMESE) {
        Some(Collision::PreferVietnamese)
    } else if has(PREFER_ENGLISH) {
        Some(Collision::PreferEnglish)
    } else if has(ENGLISH) {
        Some(Collision::English)
    } else {
        None
    }
}

/// English words made of a shorter colliding word plus a doubled key (`off`, `miss`): not a Telex escape.
pub fn is_english_double(lower_raw: &str) -> bool {
    ENGLISH_DOUBLES.binary_search(&lower_raw).is_ok()
}

/// Unaccented syllables that are at least as common in English as in Vietnamese (`can`, `go`, `to`).
pub fn is_english_homograph(lower_raw: &str) -> bool {
    ENGLISH_HOMOGRAPHS.binary_search(&lower_raw).is_ok()
}

/// See [`Collision::English`].
const ENGLISH: &[&str] = &[
    "aang", "afi", "afm", "airs", "aix", "ajay", "anja", "ari", "arif", "arms", "arn", "aru", "ary",
    "arya", "asap", "asif", "asmr", "asu", "asx", "auf", "aur", "aus", "aux", "away", "ax", "axis",
    "ayr", "bama", "bari", "bars", "bays", "beers", "bern", "berne", "bias", "bins", "boar",
    "boars", "boas", "boast", "boats", "boer", "boers", "boom", "booms", "bora", "bore", "bores",
    "boris", "born", "bose", "bosom", "bots", "boxer", "boxers", "boxes", "bucs", "bums", "bur",
    "burj", "burns", "burst", "bury", "busy", "buys", "bw", "caro", "cars", "cary", "chairs",
    "chaps", "charm", "charms", "chas", "chasm", "cheer", "chefs", "choir", "choirs", "choo",
    "chore", "chores", "chorizo", "chose", "chosen", "churn", "coast", "coats", "coax", "como",
    "coms", "conor", "cons", "cops", "cora", "core", "cores", "corn", "corsa", "corsair", "corset",
    "cosa", "cox", "cuomo", "dad", "dar", "darfur", "darn", "das", "dawn", "dawns", "days", "deem",
    "deems", "deen", "defend", "defer", "defuse", "dems", "dens", "denser", "des", "desc", "dias",
    "did", "didn", "dings", "dir", "dirs", "disc", "dist", "docs", "dodson", "doer", "doers",
    "does", "doesn", "doj", "dojo", "donor", "donors", "dons", "doom", "doon", "door", "doors",
    "dor", "dora", "dorado", "doran", "dore", "doris", "dorms", "dorn", "dorset", "dose", "dosed",
    "dost", "dots", "down", "downs", "dox", "duds", "dur", "dura", "durst", "dwarf", "dwarfs",
    "dwi", "ecs", "een", "ef", "efe", "emf", "ene", "er", "ere", "eren", "erm", "eros", "ers",
    "esc", "esme", "eso", "est", "este", "ets", "ex", "exe", "exes", "exo", "gama", "ganga",
    "gangs", "ganja", "gary", "gas", "gifs", "giro", "gis", "gist", "goats", "goer", "goers",
    "goes", "goons", "gor", "goran", "gore", "gow", "gown", "gowns", "gums", "guns", "gus", "guys",
    "gw", "gws", "hairs", "hamas", "hangar", "hangars", "haram", "harm", "harms", "haru", "hays",
    "hefner", "hens", "her", "here", "heres", "hermes", "hero", "heros", "hers", "hex", "hips",
    "hirsch", "his", "hoax", "hoes", "honors", "hons", "hoops", "hor", "horan", "horns", "hors",
    "horse", "horst", "hos", "hose", "how", "huns", "hwa", "ias", "icj", "ics", "if", "ifa", "ifrs",
    "ifs", "imf", "ims", "inf", "ings", "inr", "ins", "ips", "ira", "iras", "irene", "irs", "is",
    "isa", "isc", "ism", "isn", "isp", "isr", "isu", "keen", "keeps", "kern", "kings", "kira",
    "kits", "lawns", "lees", "les", "liar", "liars", "lips", "lira", "lisa", "lisp", "loans",
    "loom", "looms", "lor", "lora", "lore", "loren", "lori", "lose", "loser", "losers", "lows",
    "lox", "luis", "lw", "major", "majors", "mamas", "manga", "mans", "maps", "mari", "mars",
    "maru", "marwan", "mary", "meer", "meets", "meme", "memes", "mens", "mere", "mers", "mics",
    "mins", "mira", "misc", "moans", "momo", "moons", "moors", "mora", "moran", "moray", "more",
    "mores", "morn", "moron", "morons", "morse", "morsi", "moscow", "mose", "moser", "mums", "mw",
    "naan", "nair", "nama", "nana", "naps", "nar", "nasi", "nasir", "nasr", "naya", "nerf", "nero",
    "neuer", "nex", "nics", "niece", "nieces", "nips", "nis", "nix", "noir", "nora", "nori", "norm",
    "norms", "norse", "nose", "nots", "nox", "nuns", "nur", "nus", "nusra", "nuys", "nw", "nwa",
    "nws", "nys", "nyx", "oar", "oars", "oas", "oats", "oems", "of", "ofa", "oj", "ons", "ops",
    "or", "ora", "oran", "orang", "ore", "oren", "oreo", "oreos", "ores", "ori", "ors", "orson",
    "osa", "osi", "ost", "osx", "ots", "ox", "oxen", "oxfam", "oxon", "pair", "pairs", "pangs",
    "pans", "par", "pari", "paris", "parma", "pars", "pas", "paso", "past", "pasta", "pats", "pawn",
    "pawns", "pax", "pays", "pecs", "peeps", "peer", "peers", "pees", "pens", "per", "pere",
    "peres", "perez", "perf", "perm", "pero", "pers", "peruse", "pes", "peso", "pest", "pets",
    "pharma", "photos", "phys", "pics", "piece", "pieces", "pings", "pins", "pips", "pir", "pis",
    "pisa", "pits", "pius", "pix", "pixar", "poems", "poets", "poms", "pons", "poof", "poon",
    "poops", "poor", "pops", "por", "pore", "pores", "porn", "porno", "pos", "pose", "poser",
    "pots", "pows", "pox", "puja", "puns", "pups", "pur", "puree", "puri", "pus", "puts", "pw",
    "quasi", "queens", "queer", "ques", "queue", "queues", "quips", "quits", "rafi", "raju",
    "rajya", "rana", "rar", "ras", "reefs", "rees", "refer", "refers", "refs", "refuse", "reps",
    "res", "resp", "reuse", "rims", "rings", "rips", "roar", "roars", "roast", "rojas", "romo",
    "roms", "roofs", "room", "rooms", "roos", "ros", "rosa", "rosary", "rose", "rosen", "roxas",
    "runs", "rw", "samar", "sansa", "saran", "sari", "sars", "sax", "saya", "says", "see", "seem",
    "seems", "seer", "sees", "sens", "sense", "serfs", "ses", "sexes", "sif", "sims", "sings",
    "sins", "sirs", "sis", "soaps", "soar", "soars", "sofa", "sofas", "sono", "sons", "soon",
    "sora", "sore", "soren", "sores", "sos", "sosa", "sox", "sufi", "suis", "sums", "sur", "surf",
    "suri", "surya", "susana", "sworn", "swot", "sys", "taxi", "teens", "tens", "tense", "term",
    "terms", "tern", "themes", "things", "thins", "thirst", "thongs", "thorax", "thorn", "thorns",
    "thos", "those", "tics", "tongs", "tons", "tore", "tori", "torn", "tos", "town", "towns",
    "trays", "trees", "tres", "trims", "trips", "trojan", "trojans", "troops", "turf", "turn",
    "turns", "tux", "twa", "twas", "ufa", "uns", "uri", "urns", "urs", "ursa", "usa", "usaf", "usf",
    "usm", "usn", "usr", "ux", "vars", "vary", "verne", "vero", "verse", "verso", "vips", "virus",
    "visa", "voir", "voor", "vw", "wa", "war", "wars", "was", "wax", "wf", "wi", "wir", "wis", "wm",
    "wn", "won", "wop", "worm", "worms", "worn", "worst", "wot", "wps", "wr", "wrong", "wrongs",
    "wrs", "ws", "wsj", "wsu", "wu", "xanax", "xerox", "xix", "xoxo",
];

/// See [`Collision::PreferEnglish`].
const PREFER_ENGLISH: &[&str] = &[
    "afr", "afro", "afs", "air", "ansar", "anwar", "arf", "aris", "arm", "aro", "ars", "as", "asf",
    "asi", "aso", "asr", "aura", "aways", "aya", "bar", "barf", "barns", "basu", "beset", "bono",
    "boost", "boots", "burn", "bursa", "bus", "cheers", "chest", "coors", "corso", "cosmo", "cw",
    "dede", "defends", "dense", "dips", "dodo", "dw", "ems", "haji", "hari", "has", "hirst",
    "honor", "hops", "hora", "horn", "hurst", "hw", "lamar", "lars", "laura", "lets", "los", "low",
    "mama", "mar", "maris", "marx", "marys", "maxi", "moms", "mori", "musa", "nary", "nor", "now",
    "owns", "pee", "queers", "raya", "rays", "reef", "reset", "roof", "row", "rows", "seen", "sir",
    "sits", "soros", "suns", "sura", "sw", "taro", "tarzan", "tax", "taxis", "tex", "thats",
    "theres", "thurs", "tips", "tops", "tora", "torso", "towson", "trust", "tw", "vern", "vers",
    "wcs", "wong", "xerxes", "yrs",
];

/// See [`Collision::PreferVietnamese`].
const PREFER_VIETNAMESE: &[&str] = &[
    "af", "amr", "ana", "ast", "asta", "bana", "bangs", "basf", "bee", "beef", "been", "beer",
    "bees", "beets", "bets", "bits", "bois", "boo", "boon", "borno", "boron", "bosco", "bow",
    "bows", "box", "buns", "bust", "caps", "cats", "chair", "chaos", "chats", "chef", "cher",
    "chips", "chops", "chow", "chums", "cots", "cows", "cups", "cuts", "dais", "dee", "deed",
    "deeds", "deer", "def", "der", "dex", "dis", "dod", "doo", "dorm", "dos", "dow", "dowd", "dud",
    "ee", "ej", "eos", "es", "ese", "gaps", "gasp", "gays", "goo", "goof", "goon", "gust", "guts",
    "hair", "hams", "hana", "hangs", "hasan", "hasta", "haus", "hausa", "hee", "hes", "hits",
    "homs", "hows", "ij", "ir", "its", "ix", "lair", "lana", "laos", "laps", "lawn", "lax", "lays",
    "lee", "leer", "lens", "lest", "loaf", "lois", "longs", "loon", "loons", "loops", "lots",
    "lungs", "lust", "maj", "mana", "maura", "max", "maya", "mems", "mes", "mir", "mis", "mist",
    "mix", "mojo", "moon", "moro", "mos", "muir", "mus", "nas", "nee", "ner", "neue", "ngos",
    "noon", "nuts", "ono", "oops", "oro", "os", "oso", "ow", "own", "ows", "pacs", "poo", "pow",
    "queen", "quest", "raf", "raj", "rajan", "rama", "rams", "rats", "ref", "rene", "rex", "ris",
    "rojo", "roots", "rus", "sacs", "saf", "sais", "sama", "sams", "sans", "sar", "sas", "sets",
    "sips", "six", "songs", "soo", "sor", "sus", "tamar", "tapas", "taps", "tee", "ter", "terse",
    "thee", "theme", "there", "these", "this", "thus", "tits", "toast", "toes", "tomo", "too",
    "tots", "tow", "trams", "trans", "traps", "tree", "uas", "uf", "ups", "ur", "urn", "us", "var",
    "varna", "vats", "vee", "veer", "vere", "vets", "vir", "vos", "vow", "vows", "yr",
];

/// See [`Collision::MostlyVietnamese`].
const MOSTLY_VIETNAMESE: &[&str] = &[
    "aam", "aau", "acs", "ais", "aj", "ama", "amar", "ams", "anas", "ans", "aos", "aps", "ar",
    "aram", "arma", "asc", "asm", "asp", "ats", "bans", "barn", "bas", "bast", "bats", "beeps",
    "bef", "bene", "ber", "bes", "bir", "bis", "bongo", "boos", "bor", "boro", "bos", "boson",
    "buts", "caf", "cair", "cams", "cana", "cans", "car", "cas", "causa", "char", "chee", "chins",
    "cocos", "conf", "congo", "coo", "coon", "coos", "cor", "cos", "cow", "cums", "cur", "cus",
    "cusp", "dads", "dams", "dana", "dans", "dax", "daya", "ded", "dif", "dix", "eps", "esp", "gar",
    "gaya", "ghee", "gif", "gots", "haan", "hama", "hans", "har", "hast", "hats", "hist", "hof",
    "homo", "hoo", "hoof", "hoon", "hots", "hur", "hus", "huts", "huw", "ist", "kee", "ker",
    "khans", "lacs", "lama", "lar", "las", "lex", "lif", "lis", "longo", "loo", "loos", "lux",
    "lys", "macs", "mair", "mais", "mas", "mast", "mats", "mays", "mee", "meps", "mer", "mets",
    "mex", "mofo", "mono", "mons", "moo", "moor", "mor", "mow", "nast", "nats", "nene", "nes",
    "nets", "nir", "nist", "nono", "noo", "noor", "nos", "ocs", "omo", "oo", "oof", "osc", "raps",
    "ree", "roo", "roost", "rots", "rox", "sachs", "saif", "sana", "saps", "sats", "sawn", "secs",
    "seeps", "ser", "sex", "sof", "sow", "sown", "sows", "taf", "taj", "tama", "tana", "tans",
    "taos", "tar", "tarn", "tas", "tats", "teen", "tees", "tes", "thais", "thar", "ther", "thor",
    "tins", "tis", "toms", "toon", "toots", "tor", "toro", "trieste", "tris", "trois", "tur", "tyr",
    "uaw", "ucs", "usc", "usp", "ust", "uts", "uw", "uwu", "vans", "vas", "vax", "ver", "vex",
    "vis", "vix", "vor", "vox", "ys",
];

/// See [`is_english_double`].
const ENGLISH_DOUBLES: &[&str] = &[
    "aff", "arr", "ass", "barr", "bass", "bess", "boss", "burr", "buss", "cass", "corr", "cuss",
    "dass", "diff", "diss", "eff", "err", "ess", "herr", "hess", "hiss", "hoff", "hoss", "iff",
    "kerr", "lass", "less", "loss", "marr", "mass", "mess", "miss", "moss", "ness", "off", "oss",
    "parr", "pass", "piss", "purr", "puss", "raff", "ross", "russ", "sass", "tass", "tess", "toss",
    "uss", "voss",
];

/// See [`is_english_homograph`].
const ENGLISH_HOMOGRAPHS: &[&str] = &[
    "aa", "aim", "am", "an", "au", "be", "beam", "being", "ben", "bin", "bio", "boy", "buy",
    "buying", "by", "bye", "can", "ceo", "chain", "chin", "cia", "co", "coin", "com", "cum", "dam",
    "dan", "day", "de", "dean", "den", "die", "do", "doing", "don", "due", "duo", "dying", "en",
    "eu", "eye", "gain", "gang", "gay", "gen", "go", "going", "gun", "guy", "gym", "he", "hey",
    "hi", "him", "hong", "ian", "ii", "iii", "im", "in", "ion", "ken", "key", "king", "kong", "lay",
    "laying", "le", "lean", "lie", "lion", "long", "lying", "main", "man", "may", "me", "mean",
    "men", "min", "mo", "mom", "mum", "my", "ne", "no", "non", "ny", "on", "pa", "pain", "pan",
    "pay", "paying", "pen", "pie", "poem", "rain", "ram", "ran", "ray", "re", "ring", "rio", "ron",
    "roy", "ruin", "run", "ryan", "sam", "san", "say", "saying", "se", "sea", "sean", "seeing",
    "sin", "sing", "so", "son", "sue", "sum", "sun", "te", "tea", "team", "ten", "than", "the",
    "them", "then", "they", "thin", "thing", "tho", "thou", "thy", "tie", "to", "toe", "tom", "ton",
    "toy", "train", "true", "try", "trying", "um", "un", "ve", "via", "von", "ya", "ye", "yea",
    "yo", "you", "young",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_are_sorted_and_disjoint() {
        for list in [
            ENGLISH,
            PREFER_ENGLISH,
            PREFER_VIETNAMESE,
            MOSTLY_VIETNAMESE,
            ENGLISH_DOUBLES,
            ENGLISH_HOMOGRAPHS,
        ] {
            assert!(list.windows(2).all(|w| w[0] < w[1]));
        }
        let mut all = [ENGLISH, PREFER_ENGLISH, PREFER_VIETNAMESE, MOSTLY_VIETNAMESE].concat();
        let total = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), total);
    }
}
