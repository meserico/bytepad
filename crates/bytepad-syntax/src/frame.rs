use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Nest {
    Interpolation {
        language: u16,
        region: u16,
        index: u16,
    },
    Embed {
        host: u16,
        index: u16,
    },
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Tag {
    pub language: u16,
    pub closing: bool,
    pub fold: bool,
    pub embed: Option<u16>,
    pub inner: Option<u16>,
    pub names_language: bool,
    pub value: bool,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Frame {
    Region {
        language: u16,
        region: u16,
        depth: u16,
        close: Option<Arc<str>>,
    },
    Braces {
        language: u16,
        nest: Nest,
        depth: u16,
    },
    Embed {
        host: u16,
        index: u16,
        language: u16,
        closer: u16,
    },
    Tag(Tag),
    Quote {
        language: u16,
        quote: u8,
    },
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub(crate) struct State {
    pub sections: u32,
    pub frames: Vec<Frame>,
}
