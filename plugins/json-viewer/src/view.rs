use crate::json::{Kind, Label, Node, unquote};

pub const MAX_ROWS: usize = 5000;
const MAX_TEXT: usize = 120;

fn cut(text: &str) -> String {
    if text.len() <= MAX_TEXT {
        return text.to_owned();
    }
    let mut end = MAX_TEXT;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

pub fn label(text: &str, node: &Node) -> String {
    match &node.label {
        Label::Root => "$".into(),
        Label::Index(index) => index.to_string(),
        Label::Key(range) => cut(&unquote(&text[range.clone()])),
    }
}

pub fn detail(text: &str, node: &Node) -> String {
    match node.kind {
        Kind::Object => format!("{{{}}}", node.count),
        Kind::Array => format!("[{}]", node.count),
        Kind::Scalar => cut(&text[node.range.clone()]),
    }
}

fn contains(text: &str, wanted: &str) -> bool {
    match text.is_ascii() && wanted.is_ascii() {
        true => {
            let (text, wanted) = (text.as_bytes(), wanted.as_bytes());
            text.windows(wanted.len()).any(|part| part.eq_ignore_ascii_case(wanted))
        }
        false => text.to_lowercase().contains(wanted),
    }
}

pub fn visible(text: &str, nodes: &[Node], filter: &str) -> Vec<usize> {
    let wanted = filter.trim().to_lowercase();
    if wanted.is_empty() {
        return first_levels(nodes);
    }
    let mut shown = Vec::new();
    let mut taken = vec![false; nodes.len()];
    for (index, node) in nodes.iter().enumerate() {
        let key = matches!(&node.label, Label::Key(range) if contains(&text[range.clone()], &wanted));
        if !key && (node.kind != Kind::Scalar || !contains(&text[node.range.clone()], &wanted)) {
            continue;
        }
        let mut next = Some(index);
        while let Some(current) = next.filter(|current| !taken[*current]) {
            taken[current] = true;
            shown.push(current);
            next = nodes[current].parent;
        }
        if shown.len() >= MAX_ROWS {
            break;
        }
    }
    shown.sort_unstable();
    shown.truncate(MAX_ROWS);
    shown
}

fn first_levels(nodes: &[Node]) -> Vec<usize> {
    let mut depths: Vec<usize> = Vec::new();
    for node in nodes {
        if depths.len() <= node.depth {
            depths.resize(node.depth + 1, 0);
        }
        depths[node.depth] += 1;
    }
    let mut total = 0;
    let fitting = depths.iter().take_while(|count| {
        total += **count;
        total <= MAX_ROWS
    });
    let deepest = fitting.count();
    let fits = |index: &usize| nodes[*index].depth < deepest.max(2);
    (0..nodes.len()).filter(fits).take(MAX_ROWS).collect()
}

pub fn locate(text: &str, offset: usize) -> (usize, usize) {
    let mut start = 0;
    let mut line = 0;
    let bytes = text.as_bytes();
    for index in 0..offset.min(bytes.len()) {
        if bytes[index] == b'\n' || bytes[index] == b'\r' && bytes.get(index + 1) != Some(&b'\n') {
            line += 1;
            start = index + 1;
        }
    }
    let column = text.get(start..offset).map_or(0, |t| t.chars().count());
    (line, column)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;

    fn rows(text: &str, filter: &str) -> Vec<String> {
        let nodes = parse(text, false).nodes;
        let shown = visible(text, &nodes, filter);
        shown
            .into_iter()
            .map(|i| format!("{} {}", label(text, &nodes[i]), detail(text, &nodes[i])))
            .collect()
    }

    #[test]
    fn filters_with_parents() {
        let text = r#"{"Shop": {"name": "Uno", "open": true}, "list": [1, "shopper", 3]}"#;
        assert_eq!(rows(text, "").len(), 8);
        assert_eq!(rows(text, "SHOP"), ["$ {2}", "Shop {2}", "list [3]", "1 \"shopper\""]);
        assert_eq!(rows(text, "zzz").len(), 0);
    }

    #[test]
    fn large_documents_show_the_first_levels() {
        let item = format!("[{}]", vec!["1"; 100].join(","));
        let text = format!("[{}]", vec![item; 100].join(","));
        assert_eq!(rows(&text, "").len(), 101);
        let flat = format!("[{}]", vec!["1"; 9000].join(","));
        assert_eq!(rows(&flat, "").len(), MAX_ROWS);
        assert_eq!(rows(&flat, "1").len(), MAX_ROWS);
    }
}
