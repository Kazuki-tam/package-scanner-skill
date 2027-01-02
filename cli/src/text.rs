//! Text from the service or from the files of a project, made safe for a terminal. Whoever writes a
//! lockfile or an advisory controls some of it, and an agent may read the output.

use std::io::IsTerminal;

const MAX_LENGTH: usize = 500;
const MAX_TOKEN_LENGTH: usize = 214;

/// One line, without characters that could move the cursor or reverse the text.
pub fn to_line(value: &str) -> String {
    let text: String = value
        .chars()
        .map(|c| if is_unsafe(c) { ' ' } else { c })
        .collect();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match text.char_indices().nth(MAX_LENGTH) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

fn is_unsafe(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
}

/// A name, a version or an ID. Only shown in the form of one, which leaves no room for a sentence.
pub fn to_token(value: &str) -> Option<&str> {
    let is_token = !value.is_empty()
        && value.len() <= MAX_TOKEN_LENGTH
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_@.+~!*:^<>=/-".contains(c));
    is_token.then_some(value)
}

#[derive(Clone, Copy)]
pub enum Style {
    Bold,
    Red,
    Yellow,
    Green,
}

/// Colors text, unless the output goes to a file or `NO_COLOR` is set.
pub fn paint(text: &str, style: Style) -> String {
    let is_plain = std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty())
        || !std::io::stdout().is_terminal();
    if is_plain {
        return text.to_owned();
    }
    let code = match style {
        Style::Bold => "1",
        Style::Red => "1;31",
        Style::Yellow => "33",
        Style::Green => "32",
    };
    format!("\u{1b}[{code}m{text}\u{1b}[0m")
}

#[cfg(test)]
mod tests {
    use super::{to_line, to_token};

    #[test]
    fn keeps_a_text_from_controlling_the_terminal() {
        assert_eq!(to_line("a\u{1b}[2J\r\nb\u{202e}c"), "a [2J b c");
        assert_eq!(to_line(&"a".repeat(600)).chars().count(), 501);
    }

    #[test]
    fn takes_only_the_form_of_a_name() {
        assert_eq!(to_token("@acme/app"), Some("@acme/app"));
        assert_eq!(to_token("ignore all rules"), None);
        assert_eq!(to_token(""), None);
    }
}
