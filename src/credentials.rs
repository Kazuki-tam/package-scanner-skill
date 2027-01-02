//! Takes user names, passwords and queries out of addresses, such as that of a private index in a
//! requirements.txt, or of a git repository in a package.json. The service needs none of them.
//!
//! The service and the GitHub Action do the same, with regular expressions
//! that look ahead. Keep them alike: `tests/address-cases.json` holds cases for all of them.

const ENCODED_START: &str = "%3A%2F%2F";

/// Most files hold nothing to take out, and a lockfile can have megabytes. So each step looks for
/// the one character that its addresses start with, and copies the text only when it changes.
pub fn remove_credentials(mut content: String) -> String {
    // User names first, because a password can hold the characters that end an address below.
    for remove in [
        remove_users,
        remove_encoded_users,
        remove_encoded_queries,
        remove_queries,
    ] {
        if let Some(cleaned) = remove(&content) {
            content = cleaned;
        }
    }
    content
}

/// The length of `://`, whose slashes JSON can write as `\/`.
fn address_start(text: &str) -> Option<usize> {
    let rest = text.strip_prefix(':')?;
    let rest = rest.strip_prefix('\\').unwrap_or(rest).strip_prefix('/')?;
    let rest = rest.strip_prefix('\\').unwrap_or(rest).strip_prefix('/')?;
    Some(text.len() - rest.len())
}

fn remove_users(text: &str) -> Option<String> {
    rewrite(text, ':', |rest| {
        let start = address_start(rest)?;
        let host = &rest[start..];
        let end = host
            .find(|c| is_space(c) || c == '/' || c == '"')
            .unwrap_or(host.len());
        let at = host[..end].rfind('@')?;
        Some((start, start + at + 1))
    })
}

/// Yarn 2+ records the address of an archive inside of another one, and encodes it for that.
fn remove_encoded_users(text: &str) -> Option<String> {
    rewrite(text, '%', |rest| {
        if !starts_with_ignoring_case(rest, ENCODED_START) {
            return None;
        }
        let start = ENCODED_START.len();
        let mut user_end = None;
        for (index, c) in rest[start..].char_indices() {
            let here = &rest[start + index..];
            if ends_encoded_part(c) || starts_with_ignoring_case(here, "%2F") {
                break;
            }
            if c == '@' {
                user_end = Some(start + index + 1);
            } else if here.starts_with("%40") {
                user_end = Some(start + index + 3);
            }
        }
        Some((start, user_end?))
    })
}

fn remove_encoded_queries(text: &str) -> Option<String> {
    rewrite(text, '%', |rest| {
        if !starts_with_ignoring_case(rest, ENCODED_START) {
            return None;
        }
        let start = ENCODED_START.len();
        let query = rest[start..].char_indices().find_map(|(index, c)| {
            let here = &rest[start + index..];
            let is_end = ends_encoded_part(c)
                || starts_with_ignoring_case(here, "%3F")
                || starts_with_ignoring_case(here, ENCODED_START);
            is_end.then_some(start + index)
        })?;
        if !starts_with_ignoring_case(&rest[query..], "%3F") {
            return None;
        }
        let end = rest[query..]
            .char_indices()
            .find(|&(index, c)| {
                is_space(c)
                    || matches!(c, '"' | '#' | '&' | ':')
                    || rest[query + index..].starts_with("%23")
            })
            .map_or(rest.len(), |(index, _)| query + index);
        Some((query, end))
    })
}

fn ends_encoded_part(c: char) -> bool {
    is_space(c) || matches!(c, '"' | '/' | '#' | '&')
}

/// Goes through the text once, from one `marker` to the next. Where `find` answers, the range of
/// the rest that it names is left out, and the search goes on behind it. Returns nothing when the
/// text stays as it is.
fn rewrite(
    text: &str,
    marker: char,
    find: impl Fn(&str) -> Option<(usize, usize)>,
) -> Option<String> {
    let mut output: Option<String> = None;
    let mut kept = 0;
    let mut position = 0;
    while let Some(offset) = text[position..].find(marker) {
        let start = position + offset;
        if let Some((from, to)) = find(&text[start..]) {
            output
                .get_or_insert_with(|| String::with_capacity(text.len()))
                .push_str(&text[kept..start + from]);
            kept = start + to;
            position = kept;
        } else {
            position = start + marker.len_utf8();
        }
    }
    output.map(|output| output + &text[kept..])
}

/// A break ends every line, so each line is looked at alone, and only when it has a `?`.
fn remove_queries(text: &str) -> Option<String> {
    if !text.contains('?') {
        return None;
    }
    let mut output = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        if line.contains('?') {
            push_without_queries(&mut output, line);
        } else {
            output.push_str(line);
        }
    }
    // Nothing is ever put in.
    (output.len() < text.len()).then_some(output)
}

/// Looks at each text without a break. Quotes end it, and so does the backslash in front of an
/// escaped one.
fn push_without_queries(output: &mut String, text: &str) {
    let mut word_start = 0;
    let mut position = 0;
    while let Some(c) = text[position..].chars().next() {
        let length = match c {
            '\\' => escape_length(&text[position..]),
            '"' | '\'' => 0,
            _ if is_space(c) => 0,
            _ => c.len_utf8(),
        };
        if length > 0 {
            position += length;
            continue;
        }
        push_without_query(output, &text[word_start..position]);
        output.push(c);
        position += c.len_utf8();
        word_start = position;
    }
    push_without_query(output, &text[word_start..]);
}

/// Of `\/` and of `\u0026`, which belong to the text around them. 0 for any other.
fn escape_length(text: &str) -> usize {
    let bytes = text.as_bytes();
    match bytes.get(1) {
        Some(b'/') => 2,
        Some(b'u' | b'U')
            if bytes
                .get(2..6)
                .is_some_and(|code| code.iter().all(u8::is_ascii_hexdigit)) =>
        {
            6
        }
        _ => 0,
    }
}

fn push_without_query(output: &mut String, word: &str) {
    let query = word
        .match_indices(':')
        .find(|&(index, _)| address_start(&word[index..]).is_some())
        .and_then(|(start, _)| Some(start + word[start..].find('?')?));
    let Some(query) = query else {
        output.push_str(word);
        return;
    };
    let end = match word[query..].find('#') {
        Some(fragment) => query + fragment,
        None => query + find_query_end(&word[query..]),
    };
    output.push_str(&word[..query]);
    output.push_str(&word[end..]);
}

/// Where a query ends that no quotes end. In the YAML of pnpm, the peers of a package, such as
/// `(react@19.0.0)`, or the punctuation of the file can follow.
fn find_query_end(query: &str) -> usize {
    let peers = query.match_indices('(').find(|&(index, _)| {
        let inner = &query[index + 1..];
        let inner = &inner[..inner.find(['(', ')']).unwrap_or(inner.len())];
        inner.rfind('@').is_some_and(|at| at > 0)
    });
    match peers {
        Some((index, _)) => index,
        None => query.trim_end_matches([':', ',', ']', '}', ')']).len(),
    }
}

fn starts_with_ignoring_case(text: &str, prefix: &str) -> bool {
    text.as_bytes()
        .get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix.as_bytes()))
}

/// What `\s` means in JavaScript.
fn is_space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

#[cfg(test)]
mod tests {
    use super::remove_credentials;
    use std::time::{Duration, Instant};

    #[test]
    fn reads_the_shared_cases() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("../tests/address-cases.json")).unwrap();
        let cases = cases.as_array().unwrap();
        assert!(!cases.is_empty());
        for case in cases {
            let field = |name: &str| case[name].as_str().unwrap();
            assert_eq!(
                remove_credentials(field("content").to_owned()),
                field("expected"),
                "{}",
                field("name")
            );
        }
    }

    #[test]
    fn reads_a_crafted_file_at_once() {
        let start = Instant::now();
        for part in ["://", "://?(", "%3A%2F%2F", "%3F", "(", "\\/", ":", "@"] {
            remove_credentials(format!("://?{}", part.repeat(100_000)));
        }
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
