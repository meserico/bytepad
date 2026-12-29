use crate::{
    token::{Kind, Token},
    words::{Set, word, words},
};
use std::ops::Range;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Statement {
    pub range: Range<usize>,
    pub raw: bool,
}

const ROUTINES: Set = words!("procedure", "proc", "function", "trigger", "package", "event");
const LOOPS: Set = words!("if", "loop", "while", "repeat", "for");

fn is_batch(tokens: &[Token], index: usize) -> bool {
    let alone = tokens
        .get(index + 1)
        .is_none_or(|next| next.breaks > 0 || next.kind == Kind::Number);
    tokens[index].kind == Kind::Raw || tokens[index].is(word!("go")) && tokens[index].breaks > 0 && alone
}

fn is_routine(words: &[&Token]) -> bool {
    let Some(first) = words.first() else { return false };
    let next = |index: usize, list: Set| words.get(index).is_some_and(|token| token.is_any(list));
    if first.is_any(words!("create", "alter")) {
        let named = words
            .iter()
            .take(8)
            .take_while(|t| t.kind == Kind::Word || t.text == "=");
        return named.into_iter().any(|token| token.is_any(ROUTINES));
    }
    if first.is(word!("declare")) {
        return !words.get(1).is_some_and(|token| token.text.starts_with('@'));
    }
    if first.is(word!("begin")) {
        let plain = words!(
            "tran",
            "transaction",
            "work",
            "deferred",
            "immediate",
            "exclusive",
            "isolation",
            "read"
        );
        return words.len() > 1 && !next(1, plain) && words[1].kind != Kind::Semicolon;
    }
    first.is_any(words!("procedure", "function", "if", "while"))
}

fn routine_end(tokens: &[Token], start: usize) -> usize {
    let mut depth = 0usize;
    let mut began = false;
    let mut waits = None;
    let mut index = start;
    while index < tokens.len() {
        let token = &tokens[index];
        let next = tokens.get(index + 1);
        if index > start && is_batch(tokens, index) {
            return index;
        }
        if token.is(word!("begin")) && !next.is_some_and(|t| t.is_any(words!("tran", "transaction"))) {
            depth += 1;
            began = true;
        } else if token.is(word!("case")) {
            depth += 1;
        } else if token.is(word!("end")) {
            if next.is_some_and(|t| t.is_any(LOOPS)) {
                index += 2;
                continue;
            }
            depth = depth.saturating_sub(
                usize::from(!next.is_some_and(|t| t.is(word!("case"))))
                    + usize::from(next.is_some_and(|t| t.is(word!("case")))),
            );
            if next.is_some_and(|t| t.is(word!("case"))) {
                index += 1;
            }
            let finished = depth == 0 && began;
            let bare = tokens
                .get(index + 1)
                .is_none_or(|t| t.breaks > 0 && t.kind != Kind::Semicolon);
            if finished && bare && !tokens.get(index + 1).is_some_and(|t| t.is(word!("else"))) {
                return index + 1;
            }
        } else if token.kind == Kind::Semicolon && depth == 0 {
            let continues = !began
                && *waits.get_or_insert_with(|| {
                    let body = tokens[start..index]
                        .iter()
                        .any(|t| t.is_any(words!("is", "as", "declare")));
                    let quoted = tokens[start..index].iter().any(|t| t.text.starts_with('$'));
                    let mut rest = tokens[index..].iter();
                    let stop = rest.find(|t| t.is_any(words!("begin", "create", "alter", "select", "go")));
                    body && !quoted && stop.is_some_and(|t| t.is(word!("begin")))
                });
            if !continues {
                return index + 1;
            }
        }
        index += 1;
    }
    tokens.len()
}

fn trailing_comments(tokens: &[Token], mut index: usize) -> usize {
    while let Some(token) = tokens.get(index) {
        let ends = token.kind == Kind::LineComment || tokens.get(index + 1).is_none_or(|t| t.breaks > 0);
        if token.breaks > 0 || !token.is_comment() || !ends {
            break;
        }
        index += 1;
    }
    index
}

pub fn split(tokens: &[Token]) -> Vec<Statement> {
    let mut statements = Vec::new();
    let mut start = 0;
    while start < tokens.len() {
        let mut first = start;
        while tokens.get(first).is_some_and(Token::is_comment) {
            first += 1;
        }
        let words: Vec<&Token> = tokens[first..].iter().filter(|t| !t.is_comment()).take(9).collect();
        if words.is_empty() {
            let range = start..tokens.len();
            statements.push(Statement { range, raw: false });
            break;
        }
        if words[0].is(word!("delimiter")) {
            let ends = |token: &Token| token.is(word!("delimiter"));
            let next = tokens[first + 1..]
                .iter()
                .position(ends)
                .map_or(tokens.len(), |at| first + 1 + at);
            let mut end = (next + 1).min(tokens.len());
            while tokens.get(end).is_some_and(|t| t.breaks == 0) {
                end += 1;
            }
            let range = start..end;
            statements.push(Statement { range, raw: true });
            start = end;
            continue;
        }
        let (end, raw) = if is_batch(tokens, first) {
            let count = tokens.get(first + 1).is_some_and(|t| t.breaks == 0);
            (first + 1 + usize::from(count), true)
        } else if is_routine(&words) {
            (routine_end(tokens, first), true)
        } else {
            (plain_end(tokens, first), false)
        };
        let end = trailing_comments(tokens, end.max(first + 1));
        let range = start..end;
        statements.push(Statement { range, raw });
        start = end;
    }
    statements
}

fn plain_end(tokens: &[Token], first: usize) -> usize {
    let mut depth = 0usize;
    for index in first..tokens.len() {
        match tokens[index].kind {
            Kind::Open => depth += 1,
            Kind::Close => depth = depth.saturating_sub(1),
            Kind::Semicolon if depth == 0 => return index + 1,
            _ if index > first && is_batch(tokens, index) => return index,
            _ => {}
        }
    }
    tokens.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::{Dialect, tokenize};

    fn parts(text: &str) -> Vec<(String, bool)> {
        let tokens = tokenize(text, Dialect::default()).unwrap();
        let cut = |s: Statement| {
            (
                text[tokens[s.range.start].at..tokens[s.range.end - 1].end()].to_owned(),
                s.raw,
            )
        };
        split(&tokens).into_iter().map(cut).collect()
    }

    #[test]
    fn separates_statements() {
        assert_eq!(parts("select 1; -- a\nselect 2").len(), 2);
        assert_eq!(parts("select 1; -- a\nselect 2")[0].0, "select 1; -- a");
        assert_eq!(parts("select 1\nGO\nselect 2\nGO").len(), 4);
        assert_eq!(parts("-- only").len(), 1);
        assert_eq!(parts("begin; select 1; end;").len(), 3);
    }

    #[test]
    fn keeps_routines_together() {
        let oracle = "create or replace function f return int is x int; begin if a then x := case when 1=1 then 1 end; \
                      end if; return x; end f;";
        assert_eq!(
            parts(&format!("{oracle}\n/\nselect 1;")),
            [
                (oracle.to_owned(), true),
                ("/".to_owned(), true),
                ("select 1;".to_owned(), false),
            ]
        );
        let dollar = "create function f() returns int as $$ begin; end $$ language plpgsql;";
        assert_eq!(parts(&format!("{dollar} select 1;"))[0], (dollar.to_owned(), true));
        let mysql = "DELIMITER //\ncreate procedure p() begin select 1; end//\nDELIMITER ;";
        assert_eq!(parts(&format!("{mysql}\nselect 1;"))[0], (mysql.to_owned(), true));
        let tsql = "create procedure p as begin select 1; select 2 end";
        assert_eq!(parts(&format!("{tsql}\nGO\nselect 3"))[0], (tsql.to_owned(), true));
    }
}
