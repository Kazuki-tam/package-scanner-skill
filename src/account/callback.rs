//! Waits on this computer for the browser, which brings the answer of the service.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::Duration;

use percent_encoding::percent_decode_str;

use super::page::{Language, Page};
use crate::text::to_line;

const PATH: &str = "/callback";
/// Of the line that holds the address. An answer of the service has a few hundred bytes.
const MAX_LINE_BYTES: u64 = 16 * 1024;
const CONNECTION_TIMEOUT: Duration = Duration::from_secs(10);

pub struct Listener {
    listener: TcpListener,
    port: u16,
}

/// What the browser has to bring along, so that nobody else can answer.
struct Expected {
    state: String,
    issuer: String,
}

struct Request {
    /// The path and the query.
    target: String,
    language: Language,
}

/// The code to get the login with, or why there is none.
type Answer = Result<String, String>;

impl Listener {
    /// With 0, the system chooses a free port.
    pub fn bind(port: u16) -> Result<Self, String> {
        let fail = |error| format!("Could not wait for the browser at port {port}: {error}");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(fail)?;
        let port = listener.local_addr().map_err(fail)?.port();
        Ok(Self { listener, port })
    }

    pub fn redirect_uri(&self) -> String {
        format!("http://127.0.0.1:{}{PATH}", self.port)
    }

    /// Any page and any program can send something here. Only what belongs to this login counts, and
    /// nothing else ends the waiting.
    pub fn wait(self, state: &str, issuer: &str, time_to_wait: Duration) -> Answer {
        let expected = Arc::new(Expected {
            state: state.to_owned(),
            issuer: issuer.to_owned(),
        });
        let (sender, answers) = channel();
        let listener = self.listener;
        // It ends with the program.
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (sender, expected) = (sender.clone(), Arc::clone(&expected));
                // A browser also opens connections that it does not use, and others have to wait.
                thread::spawn(move || answer(stream, &expected, &sender));
            }
        });
        answers.recv_timeout(time_to_wait).unwrap_or_else(|_| {
            Err(
                "Nobody allowed pkscan in the browser in time. Run `pkscan login` again."
                    .to_owned(),
            )
        })
    }
}

fn answer(mut stream: TcpStream, expected: &Expected, sender: &Sender<Answer>) {
    let Some(request) = read_request(&stream) else {
        return;
    };
    let answer = read_answer(&request.target, expected);
    let page = match &answer {
        Some(Ok(_)) => Page::Allowed,
        Some(Err(_)) => Page::Refused,
        None => Page::Unknown,
    };
    let _ = stream.write_all(page.to_response(request.language).as_bytes());
    if let Some(answer) = answer {
        let _ = sender.send(answer);
    }
}

/// A GET request. All headers are read, because the page would not arrive when the connection ends with
/// something unread.
fn read_request(stream: &TcpStream) -> Option<Request> {
    stream.set_read_timeout(Some(CONNECTION_TIMEOUT)).ok()?;
    stream.set_write_timeout(Some(CONNECTION_TIMEOUT)).ok()?;
    let mut lines = BufReader::new(stream.take(4 * MAX_LINE_BYTES)).lines();
    let request = lines.next()?.ok()?;
    let mut language = Language::English;
    for line in lines {
        let line = line.ok()?;
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("Accept-Language")
        {
            language = Language::read(value);
        }
    }
    let target = request.strip_prefix("GET ")?.split(' ').next()?;
    Some(Request {
        target: target.to_owned(),
        language,
    })
}

/// `None` when it does not belong to this login.
fn read_answer(target: &str, expected: &Expected) -> Option<Answer> {
    let (path, query) = target.split_once('?')?;
    let read = |name: &str| {
        query.split('&').find_map(|part| {
            let (key, value) = part.split_once('=')?;
            (key == name).then(|| {
                percent_decode_str(&value.replace('+', " "))
                    .decode_utf8_lossy()
                    .into_owned()
            })
        })
    };
    if path != PATH
        || read("state")? != expected.state
        // Names the service that answers (RFC 9207).
        || read("iss")? != expected.issuer
    {
        return None;
    }
    if let Some(code) = read("code") {
        return Some(Ok(code));
    }
    let error = read("error")?;
    Some(Err(if error == "access_denied" {
        "You did not allow pkscan, so you are not logged in".to_owned()
    } else {
        let reason = read("error_description").unwrap_or(error);
        format!("The service refused the login: {}", to_line(&reason))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page for the answer with these fields, and what the login makes of it.
    fn visit(fields: &str, headers: &str) -> (String, Answer) {
        let listener = Listener::bind(0).unwrap();
        let port = listener.port;
        let target = format!("{PATH}?{fields}&state=s&iss=https%3A%2F%2Fservice.example");
        let request = format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n{headers}\r\n");
        let browser = thread::spawn(move || {
            let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
            stream.write_all(request.as_bytes()).unwrap();
            let mut page = String::new();
            stream.read_to_string(&mut page).unwrap();
            page
        });
        let answer = listener.wait("s", "https://service.example", CONNECTION_TIMEOUT);
        (browser.join().unwrap(), answer)
    }

    #[test]
    fn shows_what_became_of_it_in_the_language_of_the_browser() {
        let (page, answer) = visit("code=c", "accept-language: ja-JP,en;q=0.8\r\n");
        assert_eq!(answer.unwrap(), "c");
        assert!(page.contains("<h1>pkscan を許可しました</h1>"));

        let (page, answer) = visit("error=access_denied", "");
        assert!(answer.unwrap_err().contains("You did not allow pkscan"));
        assert!(page.contains("<h1>pkscan was not allowed</h1>"));
    }
}
