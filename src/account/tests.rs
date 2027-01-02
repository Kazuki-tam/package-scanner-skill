use std::cell::{Cell, RefCell};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use super::*;
use crate::test_server::{Request, serve};

/// A keychain in memory, which can be made to fail.
#[derive(Default)]
struct Memory {
    secret: RefCell<Option<String>>,
    refuses_writing: Cell<bool>,
}

impl Memory {
    fn with(secret: &str) -> Self {
        Self {
            secret: RefCell::new(Some(secret.to_owned())),
            ..Self::default()
        }
    }

    fn secret(&self) -> Option<String> {
        self.secret.borrow().clone()
    }
}

impl Keychain for Memory {
    fn read(&self) -> Result<Option<String>, String> {
        Ok(self.secret())
    }

    fn write(&self, secret: &str) -> Result<(), String> {
        if self.refuses_writing.get() {
            return Err("the keychain is locked".to_owned());
        }
        self.secret.replace(Some(secret.to_owned()));
        Ok(())
    }

    fn delete(&self) -> Result<(), String> {
        self.secret.replace(None);
        Ok(())
    }
}

const READ_ONLY: LoginOptions = LoginOptions {
    allow_save: false,
    port: None,
};
const SOON: Duration = Duration::from_secs(10);

fn connect(url: &str) -> Client {
    Client::new(url, SOON).unwrap()
}

fn create_login<'a>(client: &'a Client, keychain: &'a Memory) -> Login<'a> {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let number = COUNT.fetch_add(1, Ordering::Relaxed);
    let folder = std::env::temp_dir().join(format!("pkscan-login-{}", std::process::id()));
    Login::new(client, keychain, folder.join(format!("{number}.lock")))
}

fn tokens(number: u32) -> Value {
    json!({"access_token": format!("access-{number}"), "refresh_token": format!("refresh-{number}")})
}

fn account() -> Value {
    json!({"account": {"name": "Alice"}, "canRead": true, "canSave": false})
}

/// The value of a field in a query or a form.
fn field(text: &str, name: &str) -> String {
    let query = text.split_once('?').map_or(text, |(_, query)| query);
    let value = query
        .split('&')
        .find_map(|part| part.strip_prefix(&format!("{name}=")))
        .unwrap_or_else(|| panic!("no {name} in {text}"));
    percent_encoding::percent_decode_str(value)
        .decode_utf8()
        .unwrap()
        .into_owned()
}

/// Sends a request as a browser does, and gives the answer.
fn visit(redirect_uri: &str, request: &str) -> String {
    let host = redirect_uri
        .strip_prefix("http://")
        .unwrap()
        .strip_suffix("/callback")
        .unwrap();
    let mut stream = TcpStream::connect(host).unwrap();
    write!(stream, "{request} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

/// Answers a login as the browser of somebody does, with these fields and those that belong to it.
fn answer_with(fields: &'static str) -> impl Fn(&str, &LoginOptions) {
    move |address, _| {
        let redirect_uri = field(address, "redirect_uri");
        let issuer = address.split_once("/oauth2/").unwrap().0.to_owned();
        let state = field(address, "state");
        thread::spawn(move || {
            visit(
                &redirect_uri,
                &format!("GET /callback?{fields}&state={state}&iss={issuer}"),
            )
        });
    }
}

/// None of these may end the login, whoever sends them.
fn answer_as_others(address: &str) {
    let redirect_uri = field(address, "redirect_uri");
    let state = field(address, "state");
    let issuer = address.split_once("/oauth2/").unwrap().0;
    for request in [
        "GET /callback?code=evil".to_owned(),
        format!("GET /callback?code=evil&state=other&iss={issuer}"),
        format!("GET /callback?code=evil&state={state}&iss=https://evil.example"),
        format!("GET /other?code=evil&state={state}&iss={issuer}"),
        format!("GET /callback?state={state}&iss={issuer}"),
        "GET /favicon.ico".to_owned(),
    ] {
        assert!(visit(&redirect_uri, &request).starts_with("HTTP/1.1 404 "));
    }
    assert_eq!(visit(&redirect_uri, "POST /callback?code=evil"), "");
}

fn message(failure: Failure) -> String {
    match failure {
        Failure::Other(message) => message,
        Failure::LoginNeeded(message) => format!("LOGIN {message}"),
    }
}

#[test]
fn logs_in_with_the_browser() {
    let (url, requests) = serve(vec![(200, tokens(1)), (200, account())]);
    let client = connect(&url);
    let keychain = Memory::default();
    let asked = RefCell::new(String::new());

    let answer = create_login(&client, &keychain)
        .start(
            &READ_ONLY,
            &|address, _| {
                asked.replace(address.to_owned());
                let address = address.to_owned();
                thread::spawn(move || {
                    answer_as_others(&address);
                    answer_with("code=the%2Fcode")(&address, &READ_ONLY);
                });
            },
            SOON,
        )
        .unwrap();

    assert_eq!(answer, account());
    assert_eq!(keychain.secret().unwrap(), "refresh-1");

    let address = asked.into_inner();
    assert!(address.starts_with(&format!("{url}/auth/oauth2/authorize?")));
    assert_eq!(field(&address, "client_id"), CLIENT_ID);
    assert_eq!(field(&address, "scope"), "scans:read offline_access");
    assert_eq!(field(&address, "resource"), format!("{url}/mcp/teams"));
    let redirect_uri = field(&address, "redirect_uri");
    assert!(redirect_uri.starts_with("http://127.0.0.1:"));

    let Request { line, body, .. } = requests.recv().unwrap();
    assert!(line.starts_with("POST /api/auth/oauth2/token "));
    assert_eq!(field(&body, "grant_type"), "authorization_code");
    assert_eq!(field(&body, "code"), "the/code");
    assert_eq!(field(&body, "redirect_uri"), redirect_uri);
    // The address, which other programs can see, has only the hash.
    let verifier = field(&body, "code_verifier");
    assert_eq!(verifier.len(), 43);
    assert_eq!(field(&address, "code_challenge"), to_challenge(&verifier));

    let request = requests.recv().unwrap();
    assert!(request.line.starts_with("GET /api/mcp/teams/v1/account "));
    assert_eq!(request.authorization, "Bearer access-1");
}

#[test]
fn hashes_the_verifier_as_the_standard_says() {
    // The example of RFC 7636, appendix B.
    assert_eq!(
        to_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    assert_ne!(create_secret().unwrap(), create_secret().unwrap());
}

/// Ending a login whose token was used already would end the new one too, on all computers.
#[test]
fn replaces_a_login_without_ending_it_at_the_service() {
    let (url, requests) = serve(vec![(200, tokens(2)), (200, account())]);
    let client = connect(&url);
    let keychain = Memory::with("refresh-1");
    let asked = RefCell::new(String::new());

    create_login(&client, &keychain)
        .start(
            &LoginOptions {
                allow_save: true,
                port: None,
            },
            &|address, options| {
                asked.replace(field(address, "scope"));
                answer_with("code=c")(address, options);
            },
            SOON,
        )
        .unwrap();

    assert_eq!(asked.into_inner(), "scans:read scans:write offline_access");
    assert_eq!(keychain.secret().unwrap(), "refresh-2");
    let lines: Vec<_> = requests.iter().map(|request| request.line).collect();
    assert_eq!(lines.len(), 2);
    assert!(!lines.iter().any(|line| line.contains("revoke")));
}

#[test]
fn says_why_there_is_no_login() {
    let client = connect("http://127.0.0.1:1/api");
    let keychain = Memory::with("refresh-1");
    let login = create_login(&client, &keychain);
    for (fields, expected) in [
        ("error=access_denied", "You did not allow pkscan"),
        (
            "error=invalid_scope&error_description=No+such%20scope",
            "The service refused the login: No such scope",
        ),
        ("error=server_error", "refused the login: server_error"),
        ("code=c", "The request failed"),
    ] {
        let failure = login
            .start(&READ_ONLY, &answer_with(fields), SOON)
            .unwrap_err();
        let message = message(failure);
        assert!(message.contains(expected), "{message}");
    }

    let failure = login
        .start(&READ_ONLY, &|_, _| {}, Duration::from_millis(10))
        .unwrap_err();
    assert!(message(failure).contains("in time"));

    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let options = LoginOptions {
        allow_save: false,
        port: Some(taken.local_addr().unwrap().port()),
    };
    let failure = login.start(&options, &|_, _| {}, SOON).unwrap_err();
    assert!(message(failure).contains("Could not wait for the browser at port"));
    // The login before stays.
    assert_eq!(keychain.secret().unwrap(), "refresh-1");
}

#[test]
fn renews_the_login_each_time() {
    let (url, requests) = serve(vec![(200, tokens(2))]);
    let client = connect(&url);
    let keychain = Memory::with("refresh-1");

    let session = create_login(&client, &keychain).resume().unwrap();

    assert_eq!(session.access_token, "access-2");
    assert_eq!(keychain.secret().unwrap(), "refresh-2");
    let body = requests.recv().unwrap().body;
    assert_eq!(field(&body, "grant_type"), "refresh_token");
    assert_eq!(field(&body, "refresh_token"), "refresh-1");
}

/// An answer that got lost is only given again for 30 seconds.
#[test]
fn asks_again_at_once_when_an_answer_is_lost() {
    let lost = (504, Value::Null);
    // The request whose answer got lost can still hold the token.
    let in_use = (400, json!({"error": "invalid_grant"}));
    for answers in [
        vec![lost.clone(), (200, tokens(2))],
        vec![lost, in_use, (200, tokens(2))],
    ] {
        let count = answers.len();
        let (url, requests) = serve(answers);
        let client = connect(&url);
        let keychain = Memory::with("refresh-1");
        create_login(&client, &keychain).resume().unwrap();
        assert_eq!(keychain.secret().unwrap(), "refresh-2");
        for _ in 0..count {
            let body = requests.recv().unwrap().body;
            assert_eq!(field(&body, "refresh_token"), "refresh-1");
        }
    }
}

#[test]
fn asks_for_a_login_only_when_one_is_needed() {
    let client = connect("http://127.0.0.1:1/api");
    let keychain = Memory::default();
    let failure = create_login(&client, &keychain).resume().err().unwrap();
    assert_eq!(message(failure), format!("LOGIN {LOGIN_NEEDED}"));

    for (status, answer, expected, kept) in [
        (
            400,
            json!({"error": "invalid_grant", "error_description": "expired"}),
            "LOGIN Your login has ended",
            None,
        ),
        // The service no longer knows pkscan, because nobody allows it.
        (
            400,
            json!({"error": "invalid_client", "error_description": "client not found"}),
            "LOGIN Your login has ended",
            Some("refresh-1"),
        ),
        // Another try can work, so the login stays.
        (
            500,
            json!({"code": "AUTH_ERROR", "message": "Failed", "retryable": true}),
            "The service answered with HTTP 500: Failed (try again later)",
            Some("refresh-1"),
        ),
        (
            200,
            json!({"access_token": "a"}),
            "The service gave no login",
            Some("refresh-1"),
        ),
    ] {
        let (url, _requests) = serve(vec![(status, answer.clone()), (status, answer)]);
        let client = connect(&url);
        let keychain = Memory::with("refresh-1");
        let failure = create_login(&client, &keychain).resume().err().unwrap();
        let message = message(failure);
        assert!(message.starts_with(expected), "{message}");
        assert_eq!(keychain.secret().as_deref(), kept);
    }
}

/// The service takes a refresh token that comes again for stolen, and ends all logins.
#[test]
fn leaves_no_used_token_behind_when_the_new_one_cannot_be_stored() {
    let (url, requests) = serve(vec![(200, tokens(2)), (200, Value::Null)]);
    let client = connect(&url);
    let keychain = Memory::with("refresh-1");
    keychain.refuses_writing.set(true);

    let failure = create_login(&client, &keychain).resume().err().unwrap();

    assert_eq!(message(failure), "the keychain is locked");
    assert_eq!(keychain.secret(), None);
    requests.recv().unwrap();
    assert_eq!(field(&requests.recv().unwrap().body, "token"), "refresh-2");
}

#[test]
fn logs_out_here_and_at_the_service() {
    let client = connect("http://127.0.0.1:1/api");
    assert!(!create_login(&client, &Memory::default()).end().unwrap());

    // A login that the service has ended already is no problem.
    for status in [200, 400] {
        let (url, requests) = serve(vec![(status, json!({"error": "invalid_request"}))]);
        let client = connect(&url);
        let keychain = Memory::with("refresh-1");
        assert!(create_login(&client, &keychain).end().unwrap());
        assert_eq!(keychain.secret(), None);
        assert_eq!(field(&requests.recv().unwrap().body, "token"), "refresh-1");
    }

    let keychain = Memory::with("refresh-1");
    let error = create_login(&client, &keychain).end().unwrap_err();
    assert!(error.contains("but the service could not be told"));
    assert!(error.contains(ACCOUNT_PAGE));
    assert_eq!(keychain.secret(), None);
}

#[test]
fn tells_a_missing_right_from_another_failure() {
    for (status, answer, expected) in [
        (401, json!({"code": "ACCESS_REMOVED"}), LOGIN_NEEDED),
        (
            403,
            json!({"code": "NOT_GRANTED", "message": "Run pkscan login again."}),
            "The service answered with HTTP 403: Run pkscan login again.",
        ),
    ] {
        let (url, _requests) = serve(vec![(status, answer)]);
        let failure = Session::for_tests(&connect(&url)).get("/projects");
        assert_eq!(message(failure.unwrap_err()), format!("LOGIN {expected}"));
    }
    let (url, _requests) = serve(vec![(404, json!({"message": "No project"}))]);
    let failure = Session::for_tests(&connect(&url)).get("/projects");
    assert_eq!(
        message(failure.unwrap_err()),
        "The service answered with HTTP 404: No project"
    );
}

#[test]
fn says_who_is_logged_in_and_what_is_allowed() {
    let describe = |read: bool, save: bool, wanted: bool| {
        let account = json!({"account": {"name": "Al\u{1b}ice"}, "canRead": read, "canSave": save});
        describe_account(&account, wanted)
    };
    assert!(
        describe(true, true, true)
            .ends_with("Al ice. pkscan can read the scans of your teams, and save new ones.")
    );
    assert!(describe(true, false, false).contains("--allow-save"));
    assert!(describe(true, false, true).contains("You did not allow it to save any"));
    assert!(describe(false, false, false).contains("did not allow pkscan to read"));
}
