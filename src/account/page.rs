//! What the browser shows after the service sent it back to this computer.
//!
//! A page in itself: it loads nothing and runs no script. The pictures are those of the site.

use aws_lc_rs::digest::{SHA256, digest};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

const STYLE: &str = include_str!("page/style.css");
const ALLOWED: &str = include_str!("page/allowed.svg");
const REFUSED: &str = include_str!("page/refused.svg");

/// The languages of the site, where the person just was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Language {
    English,
    Japanese,
}

impl Language {
    /// From the header `Accept-Language`, which begins with the language that the person prefers.
    pub fn read(header: &str) -> Self {
        let first = header.split([',', ';', '-']).next().unwrap_or_default();
        if first.trim().eq_ignore_ascii_case("ja") {
            Language::Japanese
        } else {
            Language::English
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    /// The login can still fail after it, so it only says what the person did.
    Allowed,
    Refused,
    /// Somebody else, or a page of an earlier login.
    Unknown,
}

struct Texts {
    title: &'static str,
    description: &'static str,
    /// What to do in the terminal, and the command for it.
    next: Option<(&'static str, &'static str)>,
}

impl Page {
    /// The whole answer, with its headers.
    pub fn to_response(self, language: Language) -> String {
        let status = match self {
            Page::Allowed | Page::Refused => "200 OK",
            Page::Unknown => "404 Not Found",
        };
        let page = self.to_html(language);
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nContent-Security-Policy: default-src 'none'; style-src 'sha256-{}'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{page}",
            page.len(),
            STANDARD.encode(digest(&SHA256, STYLE.as_bytes())),
        )
    }

    fn to_html(self, language: Language) -> String {
        let Texts {
            title,
            description,
            next,
        } = self.texts(language);
        let (class, picture) = match self {
            Page::Allowed => ("is-allowed", ALLOWED),
            Page::Refused => ("is-refused", REFUSED),
            Page::Unknown => ("is-unknown", ""),
        };
        let language = match language {
            Language::English => "en",
            Language::Japanese => "ja",
        };
        let stub = next.map_or_else(String::new, |(text, command)| {
            format!("<div class=\"stub\"><p>{text}</p><code>{command}</code></div>")
        });
        format!(
            "<!doctype html><html lang=\"{language}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>{title}</title><style>{STYLE}</style></head><body><main class=\"{class}\"><div class=\"slip\">{picture}<h1>{title}</h1><p>{description}</p></div>{stub}</main></body></html>"
        )
    }

    fn texts(self, language: Language) -> Texts {
        let (title, description, next) = match (self, language) {
            (Page::Allowed, Language::English) => (
                "You allowed pkscan",
                "Close this page and go back to your terminal.",
                Some(("List the projects of your teams", "pkscan projects")),
            ),
            (Page::Allowed, Language::Japanese) => (
                "pkscan を許可しました",
                "この画面を閉じて、ターミナルに戻ってください。",
                Some(("チームのプロジェクトを一覧で見る", "pkscan projects")),
            ),
            (Page::Refused, Language::English) => (
                "pkscan was not allowed",
                "Close this page. Your terminal shows the reason.",
                Some(("Log in again", "pkscan login")),
            ),
            (Page::Refused, Language::Japanese) => (
                "許可されませんでした",
                "この画面を閉じてください。理由はターミナルに表示しています。",
                Some(("もう一度ログインする", "pkscan login")),
            ),
            (Page::Unknown, Language::English) => (
                "Nothing to see here",
                "This page does not belong to a login of pkscan that is going on.",
                None,
            ),
            (Page::Unknown, Language::Japanese) => (
                "表示するものがありません",
                "このページは、実行中の pkscan のログインのものではありません。",
                None,
            ),
        };
        Texts {
            title,
            description,
            next,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speaks_the_language_of_the_browser() {
        for header in ["ja", "ja-JP,ja;q=0.9,en;q=0.8", " JA;q=1"] {
            assert_eq!(Language::read(header), Language::Japanese, "{header}");
        }
        for header in ["", "en-US,ja;q=0.9", "jam", "fr"] {
            assert_eq!(Language::read(header), Language::English, "{header}");
        }
    }

    #[test]
    fn needs_nothing_from_elsewhere() {
        for page in [Page::Allowed, Page::Refused, Page::Unknown] {
            for language in [Language::English, Language::Japanese] {
                let response = page.to_response(language);
                let (headers, html) = response.split_once("\r\n\r\n").unwrap();
                assert!(headers.contains(&format!("Content-Length: {}\r\n", html.len())));
                assert!(headers.contains("default-src 'none'; style-src 'sha256-"));
                for part in ["<script", "http:", "https:", "style=", "@import"] {
                    assert!(!html.contains(part), "{part}");
                }
                assert_eq!(html.matches("<style>").count(), 1);
            }
        }
    }
}
