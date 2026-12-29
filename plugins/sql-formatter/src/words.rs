const KEYWORDS: &[&str] = &[
    "add",
    "all",
    "alter",
    "analyze",
    "and",
    "anti",
    "any",
    "apply",
    "as",
    "asc",
    "begin",
    "between",
    "bigint",
    "boolean",
    "by",
    "cascade",
    "case",
    "cast",
    "char",
    "check",
    "collate",
    "column",
    "commit",
    "conflict",
    "constraint",
    "create",
    "cross",
    "current_date",
    "current_timestamp",
    "database",
    "decimal",
    "default",
    "delete",
    "desc",
    "distinct",
    "do",
    "drop",
    "duplicate",
    "else",
    "end",
    "escape",
    "except",
    "exists",
    "explain",
    "false",
    "fetch",
    "filter",
    "following",
    "for",
    "foreign",
    "from",
    "full",
    "grant",
    "group",
    "having",
    "if",
    "ilike",
    "in",
    "index",
    "inner",
    "insert",
    "int",
    "integer",
    "intersect",
    "interval",
    "into",
    "is",
    "join",
    "lateral",
    "left",
    "like",
    "limit",
    "matched",
    "merge",
    "minus",
    "natural",
    "not",
    "nothing",
    "null",
    "nulls",
    "numeric",
    "offset",
    "on",
    "or",
    "order",
    "outer",
    "over",
    "partition",
    "preceding",
    "primary",
    "qualify",
    "recursive",
    "references",
    "replace",
    "returning",
    "revoke",
    "right",
    "rollback",
    "rows",
    "select",
    "semi",
    "set",
    "smallint",
    "table",
    "temporary",
    "then",
    "to",
    "top",
    "true",
    "truncate",
    "unbounded",
    "union",
    "unique",
    "update",
    "using",
    "values",
    "varchar",
    "view",
    "when",
    "where",
    "window",
    "with",
    "within",
];
const OTHERS: &[&str] = &[
    "asof",
    "declare",
    "deferred",
    "delimiter",
    "distinctrow",
    "e",
    "event",
    "exclusive",
    "first",
    "function",
    "global",
    "go",
    "immediate",
    "isolation",
    "key",
    "loop",
    "next",
    "package",
    "percent",
    "proc",
    "procedure",
    "read",
    "repeat",
    "straight_join",
    "tran",
    "transaction",
    "trigger",
    "while",
    "work",
];
const FIRST_OTHER: u8 = 128;

const fn starts(words: &[&str]) -> [u8; 27] {
    let mut starts = [0; 27];
    let mut index = 0;
    while index < words.len() {
        starts[(words[index].as_bytes()[0] - b'a') as usize + 1] = index as u8 + 1;
        index += 1;
    }
    let mut letter = 1;
    while letter < 27 {
        if starts[letter] == 0 {
            starts[letter] = starts[letter - 1];
        }
        letter += 1;
    }
    starts
}

const KEYWORD_STARTS: [u8; 27] = starts(KEYWORDS);
const OTHER_STARTS: [u8; 27] = starts(OTHERS);

#[derive(Clone, Copy)]
pub struct Set([u64; 4]);

impl Set {
    #[inline(always)]
    pub fn has(self, word: u8) -> bool {
        self.0[usize::from(word >> 6)] >> (word & 63) & 1 == 1
    }
}

const fn same(a: &[u8], b: &[u8]) -> bool {
    let mut index = 0;
    while index < a.len() && index < b.len() && a[index] == b[index] {
        index += 1;
    }
    index == a.len() && index == b.len()
}

pub const fn id(word: &str) -> u8 {
    let mut index = 0;
    while index < KEYWORDS.len() {
        if same(KEYWORDS[index].as_bytes(), word.as_bytes()) {
            return index as u8 + 1;
        }
        index += 1;
    }
    index = 0;
    while !same(OTHERS[index].as_bytes(), word.as_bytes()) {
        index += 1;
    }
    index as u8 + FIRST_OTHER
}

pub const fn set(words: &[&str]) -> Set {
    let mut bits = [0; 4];
    let mut index = 0;
    while index < words.len() {
        let id = id(words[index]);
        bits[(id >> 6) as usize] |= 1 << (id & 63);
        index += 1;
    }
    Set(bits)
}

macro_rules! word {
    ($word:literal) => {
        const { $crate::words::id($word) }
    };
}

macro_rules! words {
    ($($word:literal),* $(,)?) => {
        const { $crate::words::set(&[$($word),*]) }
    };
}

pub(crate) use {word, words};

pub fn is_keyword(word: u8) -> bool {
    word != 0 && word < FIRST_OTHER
}

pub fn find(text: &str) -> u8 {
    let bytes = text.as_bytes();
    let first = bytes.first().map_or(0, |first| (first | 32).wrapping_sub(b'a')) as usize;
    if first >= 26 {
        return 0;
    }
    for (words, starts, base) in [(KEYWORDS, &KEYWORD_STARTS, 1), (OTHERS, &OTHER_STARTS, FIRST_OTHER)] {
        for index in starts[first]..starts[first + 1] {
            let word = words[usize::from(index)];
            if word.len() == bytes.len() && word.as_bytes().iter().zip(bytes).all(|(a, b)| *a == b | 32 || a == b) {
                return index + base;
            }
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_every_word() {
        for word in KEYWORDS.iter().chain(OTHERS) {
            assert_eq!(find(&word.to_uppercase()), id(word));
        }
        assert!(KEYWORDS.is_sorted() && OTHERS.is_sorted());
        assert_eq!((find("selec"), find("è"), find("1"), find("")), (0, 0, 0, 0));
        assert!(words!("select", "go").has(find("Go")) && !is_keyword(find("go")));
    }
}
