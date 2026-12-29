mod date;
mod make;
mod random;

use bytepad_plugin::{
    Edit, Editor, Error, Event, Plugin, Value, Widget, checked_value, register, selected_value, text_value,
};
use make::{Password, Span, Unit};
use random::Random;

const PATTERN: &str = "date-pattern";
const MAX_COUNT: usize = 10_000;
const MAX_LENGTH: usize = 1024;
const MAX_CHARACTERS: usize = 200_000;

struct Generators {
    password: (Password, usize),
    numbers: [String; 4],
    text: (usize, usize),
}

impl Default for Generators {
    fn default() -> Self {
        let password = Password {
            length: 20,
            sets: [true; 4],
            avoid_lookalikes: true,
        };
        Self {
            password: (password, 1),
            numbers: ["1", "100", "0", "1"].map(str::to_owned),
            text: (0, 3),
        }
    }
}

register!(Generators);

type Source<'a> = Random<&'a mut dyn FnMut(usize) -> Result<Vec<u8>, Error>>;

impl Plugin for Generators {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { id } => match id.as_str() {
                "uuid4" => insert(editor, |random, _| make::uuid4(random)),
                "uuid7" => {
                    let now = editor.now()?;
                    let millis = u64::try_from(now.seconds).unwrap_or(0).saturating_mul(1000) + u64::from(now.millis);
                    let mut start = None;
                    insert(editor, |random, index| {
                        let first = match start {
                            Some(first) => first,
                            None => *start.insert(random.index(4096)?),
                        };
                        let order = first + index;
                        let milliseconds = millis.saturating_add((order >> 12) as u64);
                        make::uuid7(random, milliseconds, (order & 0xfff) as u16)
                    })
                }
                "password" => self.ask_password(editor),
                "number" => self.ask_numbers(editor),
                "text" => self.ask_text(editor),
                "date" => ask_date(editor),
                _ => {
                    let pattern = editor.load_data(PATTERN)?;
                    insert_date(editor, pattern.as_deref().unwrap_or(date::PATTERNS[0]))
                }
            },
            Event::Dialog { dialog, values } => match dialog.as_str() {
                "password" => self.insert_passwords(editor, &values),
                "number" => self.insert_numbers(editor, &values),
                "text" => self.insert_text(editor, &values),
                _ => {
                    let own = text_value(&values, "pattern").trim();
                    let known = date::PATTERNS.get(selected_value(&values, "format"));
                    let pattern = if own.is_empty() {
                        known.copied().unwrap_or_default()
                    } else {
                        own
                    };
                    editor.store_data(PATTERN, Some(pattern.to_owned()))?;
                    insert_date(editor, pattern)
                }
            },
            _ => Ok(()),
        }
    }
}

fn insert(editor: &Editor, mut make: impl FnMut(&mut Source, usize) -> Result<String, Error>) -> Result<(), Error> {
    let document = editor.active()?;
    let mut source = |count| editor.random(count);
    let mut random: Source = Random::new(&mut source);
    let mut edits = Vec::new();
    for (index, selection) in editor.selections(document)?.iter().enumerate() {
        edits.push(Edit {
            range: selection.range(),
            text: make(&mut random, index)?,
        });
    }
    editor.edit(document, edits)
}

fn insert_date(editor: &Editor, pattern: &str) -> Result<(), Error> {
    let now = editor.now()?;
    editor.insert(date::format(pattern, now.seconds, now.offset))
}

fn input(id: &str, label: String, value: impl ToString) -> Widget {
    Widget::Input {
        id: id.into(),
        label,
        value: value.to_string(),
    }
}

fn check(id: &str, label: String, value: bool) -> Widget {
    Widget::Checkbox {
        id: id.into(),
        label,
        value,
    }
}

fn number(editor: &Editor, values: &[(String, Value)], id: &str, highest: usize) -> Result<usize, Error> {
    let number = text_value(values, id).trim().parse().ok();
    let number = number.filter(|number| (1..=highest).contains(number));
    number.ok_or_else(|| editor.tr_with("limit", &[("highest", &highest)]).into())
}

fn ask_date(editor: &Editor) -> Result<(), Error> {
    let now = editor.now()?;
    let last = editor.load_data(PATTERN)?.unwrap_or_default();
    let known = date::PATTERNS.iter().position(|pattern| *pattern == last);
    let samples = date::PATTERNS
        .iter()
        .map(|pattern| date::format(pattern, now.seconds, now.offset));
    let widgets = vec![
        Widget::Choice {
            id: "format".into(),
            label: editor.tr("format"),
            options: samples.collect(),
            selected: known.unwrap_or(0),
        },
        input(
            "pattern",
            editor.tr("own_format"),
            if known.is_some() { "" } else { &last },
        ),
        Widget::Code("YYYY MM DD HH mm ss Z\nYY MMM ddd hh A ZZ X [text]".into()),
    ];
    editor.show_dialog("date", editor.tr("date_title"), editor.tr("insert"), widgets)
}

impl Generators {
    fn ask_password(&self, editor: &Editor) -> Result<(), Error> {
        let (options, count) = &self.password;
        let widgets = vec![
            input("length", editor.tr("length"), options.length),
            check("lower", editor.tr("lower"), options.sets[0]),
            check("upper", editor.tr("upper"), options.sets[1]),
            check("digits", editor.tr("digits"), options.sets[2]),
            check("symbols", editor.tr("symbols"), options.sets[3]),
            check("clear", editor.tr("clear"), options.avoid_lookalikes),
            input("count", editor.tr("count"), count),
        ];
        editor.show_dialog("password", editor.tr("password_title"), editor.tr("insert"), widgets)
    }

    fn insert_passwords(&mut self, editor: &Editor, values: &[(String, Value)]) -> Result<(), Error> {
        let options = Password {
            length: number(editor, values, "length", MAX_LENGTH)?,
            sets: ["lower", "upper", "digits", "symbols"].map(|id| checked_value(values, id)),
            avoid_lookalikes: checked_value(values, "clear"),
        };
        if options.sets == [false; 4] {
            return Err(editor.error("no_characters"));
        }
        let count = number(editor, values, "count", MAX_CHARACTERS / options.length)?;
        insert(editor, |random, _| lines(count, || make::password(random, &options)))?;
        self.password = (options, count);
        Ok(())
    }

    fn ask_numbers(&self, editor: &Editor) -> Result<(), Error> {
        let [low, high, decimals, count] = &self.numbers;
        let widgets = vec![
            input("low", editor.tr("lowest"), low),
            input("high", editor.tr("highest"), high),
            input("decimals", editor.tr("decimals"), decimals),
            input("count", editor.tr("count"), count),
        ];
        editor.show_dialog("number", editor.tr("number_title"), editor.tr("insert"), widgets)
    }

    fn insert_numbers(&mut self, editor: &Editor, values: &[(String, Value)]) -> Result<(), Error> {
        let count = number(editor, values, "count", MAX_COUNT)?;
        let decimals = text_value(values, "decimals").trim();
        let decimals = if decimals.is_empty() {
            Some(0)
        } else {
            decimals.parse().ok()
        };
        let span = decimals
            .filter(|decimals| *decimals <= 15)
            .and_then(|decimals| Span::new(text_value(values, "low"), text_value(values, "high"), decimals))
            .ok_or_else(|| editor.error("bad_range"))?;
        insert(editor, |random, _| lines(count, || span.pick(random)))?;
        self.numbers = ["low", "high", "decimals", "count"].map(|id| text_value(values, id).to_owned());
        Ok(())
    }

    fn ask_text(&self, editor: &Editor) -> Result<(), Error> {
        let widgets = vec![
            input("count", editor.tr("count"), self.text.1),
            Widget::Choice {
                id: "unit".into(),
                label: editor.tr("unit"),
                options: vec![editor.tr("paragraphs"), editor.tr("sentences"), editor.tr("words")],
                selected: self.text.0,
            },
        ];
        editor.show_dialog("text", editor.tr("text_title"), editor.tr("insert"), widgets)
    }

    fn insert_text(&mut self, editor: &Editor, values: &[(String, Value)]) -> Result<(), Error> {
        let choice = selected_value(values, "unit");
        let (unit, highest) = match choice {
            0 => (Unit::Paragraphs, 200),
            1 => (Unit::Sentences, 1000),
            _ => (Unit::Words, MAX_COUNT),
        };
        let count = number(editor, values, "count", highest)?;
        insert(editor, |random, _| make::placeholder(random, unit, count))?;
        self.text = (choice, count);
        Ok(())
    }
}

fn lines(count: usize, mut make: impl FnMut() -> Result<String, Error>) -> Result<String, Error> {
    let values: Result<Vec<String>, Error> = (0..count).map(|_| make()).collect();
    Ok(values?.join("\n"))
}
