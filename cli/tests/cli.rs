//! Runs the program against a server on this machine that answers as the service does.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use serde_json::{Value, json};

struct Request {
    /// The method, the path and the query.
    line: String,
    body: String,
}

/// Gives one answer after the other, and hands over what was asked.
fn serve(answers: Vec<(u16, Value)>) -> (String, Receiver<Request>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/api", listener.local_addr().unwrap());
    let (sender, requests) = channel();
    thread::spawn(move || {
        for (status, answer) in answers {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut length = 0;
            loop {
                let mut header = String::new();
                reader.read_line(&mut header).unwrap();
                if header.trim().is_empty() {
                    break;
                }
                if let Some(value) = header.to_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let body = String::from_utf8(body).unwrap();
            let answer = answer.to_string();
            write!(
                stream,
                "HTTP/1.1 {status} OK\r\nContent-Length: {}\r\nLocation: http://127.0.0.1:1/\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            )
            .unwrap();
            if sender.send(Request { line, body }).is_err() {
                return;
            }
        }
    });
    (address, requests)
}

struct Folder(PathBuf);

impl Folder {
    fn new(files: &[(&str, &str)]) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "package-scanner-cli-{}-{number}",
            std::process::id()
        ));
        // Marks the folder as a repository, so that nothing above it is read.
        fs::create_dir_all(path.join(".git")).unwrap();
        for (name, content) in files {
            let file = path.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, content).unwrap();
        }
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(directory: &Path, url: &str, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_package-scanner-cli"))
        .args(arguments)
        .args(["--base-url", url, "--timeout", "10"])
        .current_dir(directory)
        .env("NO_PROXY", "127.0.0.1")
        .env_remove("SSL_CERT_FILE")
        .output()
        .unwrap()
}

/// A server that nothing listens at, for what must fail before anything is sent.
const NOWHERE: &str = "http://127.0.0.1:1/api";

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

fn clean(ecosystems: &[&str]) -> Value {
    json!({
        "summary": {"total": 1, "malwareCount": 0, "vulnerabilityCount": 0},
        "ecosystems": ecosystems,
        "malware": [],
        "vulnerabilities": [],
        "assessment": {"verdict": "clear", "isComplete": true, "actions": []},
    })
}

fn vulnerable(severity: &str) -> Value {
    json!({
        "summary": {"total": 3, "malwareCount": 0, "vulnerabilityCount": 1},
        "ecosystems": ["npm"],
        "malware": [],
        "vulnerabilities": [
            {"packageName": "old", "version": "1.0.0", "vulnId": "GHSA-1", "severity": severity},
        ],
        "assessment": {"verdict": "vulnerable", "isComplete": true, "actions": [
            {"type": "update-package", "name": "old", "version": "1.0.0", "isDirect": true, "targetVersion": "1.0.1"},
        ]},
    })
}

const LOCKFILE: (&str, &str) = ("package-lock.json", r#"{"lockfileVersion":3}"#);

#[test]
fn sends_what_it_finds_without_credentials() {
    let (url, requests) = serve(vec![(200, clean(&["npm", "composer", "pypi"]))]);
    let folder = Folder::new(&[
        (
            "package-lock.json",
            r#"{"resolved":"https://user:secret@x.example/a.tgz?token=secret"}"#,
        ),
        ("package.json", r#"{"name":"app"}"#),
        (".nvmrc", "24"),
        ("composer.lock", "{}"),
        (".php-version", " \n"),
        ("uv.lock", "version = 1"),
        ("requirements.txt", "requests"),
        (".env", "KEY=secret"),
        (".npmrc", "//x.example/:_authToken=secret"),
        ("Dockerfile", "ENV KEY=secret"),
        (".package-scanner.json", r#"{"privateScopes":["@acme"]}"#),
    ]);

    let output = run(&folder.0, &url, &["scan"]);
    let request = requests.recv().unwrap();

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(stdout(&output).contains("No known malware or vulnerabilities. 1 package scanned."));
    assert!(
        request
            .line
            .starts_with("POST /api/ci/analyze/raw?manager=npm&storeReport=false&privateScopes=")
    );
    assert!(request.line.contains("acme"));
    assert!(!request.body.contains("secret"));
    assert!(request.body.contains("https://x.example/a.tgz\""));
    let fields: Vec<_> = request
        .body
        .split("form-data; name=\"")
        .skip(1)
        .map(|part| part.split('"').next().unwrap())
        .collect();
    assert_eq!(
        fields,
        [
            "lockfile",
            "package-json",
            "node-version-file",
            "composer-lock",
            "python-lock"
        ]
    );
}

#[test]
fn fails_at_the_chosen_severity() {
    let folder = Folder::new(&[LOCKFILE]);
    for (severity, arguments, code) in [
        ("HIGH", vec!["scan"], 1),
        ("MEDIUM", vec!["scan"], 0),
        ("MEDIUM", vec!["scan", "--fail-on", "moderate"], 1),
        ("CRITICAL", vec!["scan", "--fail-on", "malware"], 0),
        ("UNKNOWN", vec!["scan", "--fail-on", "low"], 1),
    ] {
        let (url, _requests) = serve(vec![(200, vulnerable(severity))]);
        let output = run(&folder.0, &url, &arguments);
        assert_eq!(output.status.code(), Some(code), "{severity} {arguments:?}");
        assert!(stdout(&output).contains("Next: update to 1.0.1"));
    }
}

#[test]
fn prints_the_answer_as_json_alone() {
    let (url, _requests) = serve(vec![(200, vulnerable("HIGH"))]);
    let folder = Folder::new(&[LOCKFILE]);

    let output = run(&folder.0, &url, &["scan", "--json"]);

    assert_eq!(output.status.code(), Some(1));
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(answer["schemaVersion"], 1);
    assert_eq!(answer["outcome"], "failed");
    assert_eq!(answer["verdict"], "vulnerable");
    assert_eq!(answer["files"][0]["kind"], "lockfile");
    assert_eq!(answer["report"]["vulnerabilities"][0]["vulnId"], "GHSA-1");
}

#[test]
fn does_not_read_a_gap_as_a_clean_result() {
    let folder = Folder::new(&[LOCKFILE, ("composer.lock", "{}")]);
    let mut incomplete = clean(&["npm", "composer"]);
    incomplete["assessment"] =
        json!({"isComplete": false, "actions": [{"type": "scan-again", "uncheckedCount": 1}]});

    for (arguments, code) in [
        (vec!["scan"], 2),
        (vec!["scan", "--allow-incomplete"], 0),
        (vec!["scan", "--fail-on", "never"], 0),
    ] {
        let (url, _requests) = serve(vec![(200, incomplete.clone())]);
        let output = run(&folder.0, &url, &arguments);
        assert_eq!(output.status.code(), Some(code), "{arguments:?}");
        assert!(stdout(&output).contains("Nothing was found, but not everything was checked"));
    }

    // The project says itself that nobody else may know of these.
    incomplete["assessment"]["actions"] = json!([{"type": "check-privately", "packageCount": 1,
        "packages": [{"name": "@acme/app", "version": "1.0.0"}]}]);
    let (url, _requests) = serve(vec![(200, incomplete.clone())]);
    let output = run(&folder.0, &url, &["scan"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("Private, so they were not looked up: @acme/app 1.0.0"));

    // One from a private registry is listed for its source, and only counts as private when all are.
    for (packages, count, code) in [
        (
            json!([{"name": "@acme/app"}, {"name": "acme/app", "ecosystem": "composer"}, {"name": "acme_app", "ecosystem": "pypi"}]),
            3,
            0,
        ),
        (json!([{"name": "@acme/app"}]), 30, 2),
        (json!([{"name": "@acme-other/app"}]), 1, 2),
        (json!([{"name": "acme-app"}]), 1, 2),
    ] {
        let scoped = Folder::new(&[
            LOCKFILE,
            (".package-scanner.json", r#"{"privateScopes":["@acme"]}"#),
        ]);
        incomplete["assessment"]["actions"] =
            json!([{"type": "confirm-sources", "packageCount": count, "packages": packages}]);
        let (url, _requests) = serve(vec![(200, incomplete.clone())]);
        let output = run(&scoped.0, &url, &["scan"]);
        assert_eq!(output.status.code(), Some(code), "{packages}");
    }

    // A later version of the service can name a gap that this one does not know.
    incomplete["assessment"]["actions"] =
        json!([{"type": "check-privately", "packages": []}, {"type": "new-gap"}]);
    let (url, _requests) = serve(vec![(200, incomplete.clone())]);
    let output = run(&folder.0, &url, &["scan"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).contains("does not know (new-gap)"));

    // Nothing says what is missing.
    incomplete["assessment"]["actions"] = json!([]);
    let (url, _requests) = serve(vec![(200, incomplete)]);
    assert_eq!(run(&folder.0, &url, &["scan"]).status.code(), Some(2));

    let mut without_list = clean(&["npm", "composer"]);
    without_list.as_object_mut().unwrap().remove("malware");
    let mut miscounted = clean(&["npm", "composer"]);
    miscounted["summary"]["vulnerabilityCount"] = json!(2);
    for (status, answer) in [
        (200, clean(&["npm"])),
        (200, without_list),
        (200, miscounted),
        (200, json!("text")),
        (302, clean(&["npm", "composer"])),
        (
            503,
            json!({"code": "MALWARE_LIST_UNAVAILABLE", "message": "No list", "retryable": true}),
        ),
    ] {
        let (url, _requests) = serve(vec![(status, answer.clone())]);
        let output = run(&folder.0, &url, &["scan"]);
        assert_eq!(output.status.code(), Some(2), "{status} {answer}");
        assert!(stderr(&output).contains("error: "));
    }
}

#[test]
fn leaves_out_a_requirements_file_that_nobody_named() {
    let refusal =
        json!({"code": "INVALID_PYTHON_FILE", "message": "Not readable", "retryable": false});
    let folder = Folder::new(&[
        LOCKFILE,
        ("requirements.txt", "mkdocs"),
        (".python-version", "3.14"),
    ]);

    let (url, requests) = serve(vec![(400, refusal.clone()), (200, clean(&["npm"]))]);
    let output = run(&folder.0, &url, &["scan", "--json"]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(answer["isComplete"], false);
    assert!(
        answer["skippedFiles"][0]["path"]
            .as_str()
            .unwrap()
            .contains("requirements.txt")
    );
    assert!(stderr(&output).contains("requirements.txt was not scanned"));
    assert!(requests.recv().unwrap().body.contains("mkdocs"));
    assert!(!requests.recv().unwrap().body.contains("python"));

    let (url, _requests) = serve(vec![(400, refusal)]);
    let output = run(&folder.0, &url, &["scan", "--lockfile", "requirements.txt"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("Not readable"));
}

#[test]
fn refuses_files_that_it_must_not_send() {
    let folder = Folder::new(&[
        LOCKFILE,
        (".env", "KEY=secret"),
        ("wp-config.php", "secret"),
        ("list.json", r#"[{"id":"GHSA-1","token":"secret"}]"#),
        ("empty/composer.lock", ""),
        ("scopes/yarn.lock", "a"),
        (
            "scopes/.package-scanner.json",
            r#"{"privateScopes":["acme"]}"#,
        ),
        ("manifest/package.json", "{}"),
    ]);
    for (arguments, message) in [
        (vec!["--lockfile", ".env"], "Refusing to send"),
        (vec!["--dockerfile", ".env"], "Refusing to send"),
        (
            vec!["--wordpress-plugins", "wp-config.php"],
            "Refusing to send",
        ),
        (
            vec!["--accepted-vulnerabilities", "list.json"],
            "can only have the fields",
        ),
        (vec!["--lockfile", "missing/yarn.lock"], "Could not read"),
        (vec!["empty"], "The file is empty"),
        (vec!["scopes"], "privateScopes must be"),
        (vec!["manifest"], "A package.json alone"),
        (vec!["nowhere"], "Not a directory"),
    ] {
        let arguments = [vec!["scan"], arguments].concat();
        let output = run(&folder.0, NOWHERE, &arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
        assert!(stderr(&output).contains(message), "{}", stderr(&output));
    }
}

#[cfg(unix)]
#[test]
fn refuses_a_link_to_another_file() {
    let folder = Folder::new(&[(".npmrc", "secret")]);
    std::os::unix::fs::symlink(".npmrc", folder.0.join("package-lock.json")).unwrap();

    let output = run(&folder.0, NOWHERE, &["scan"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("a link to a file with another name: .npmrc"));
}

#[test]
fn lists_the_files_without_sending_them() {
    let folder = Folder::new(&[LOCKFILE, ("yarn.lock", "a")]);

    let output = run(&folder.0, NOWHERE, &["scan", "--dry-run"]);

    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("package-lock.json (lockfile, 21 bytes)"));
    assert!(stderr(&output).contains("yarn.lock was not scanned"));
}

#[test]
fn does_not_pass_with_a_second_lockfile() {
    let folder = Folder::new(&[LOCKFILE, ("yarn.lock", "a")]);

    let (url, _requests) = serve(vec![(200, clean(&["npm"]))]);
    assert_eq!(run(&folder.0, &url, &["scan"]).status.code(), Some(2));

    let (url, _requests) = serve(vec![(200, clean(&["npm"]))]);
    let output = run(&folder.0, &url, &["scan", "--lockfile", "yarn.lock"]);
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn checks_the_release_that_a_package_leads_to() {
    let advisories =
        json!({"name": "app", "version": "2.0.0", "status": "ok", "hits": [], "total": 0});
    let listed = json!({"name": "app", "version": "2.0.0", "hits": [{"version": "2.0.0", "reason": "MALWARE"}]});
    let unlisted = json!({"name": "app", "version": "2.0.0", "hits": []});
    let folder = Folder::new(&[]);

    let (url, requests) = serve(vec![(200, advisories.clone()), (200, listed.clone())]);
    let output = run(&folder.0, &url, &["check", "app"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).contains("app 2.0.0 (npm)"));
    assert!(
        requests
            .recv()
            .unwrap()
            .line
            .contains("/package/vulnerabilities?name=app ")
    );
    assert!(
        requests
            .recv()
            .unwrap()
            .line
            .contains("/malware-db/search?name=app&version=2.0.0 ")
    );

    let (url, _requests) = serve(vec![
        (200, advisories.clone()),
        (200, unlisted.clone()),
        (200, listed),
    ]);
    let output = run(&folder.0, &url, &["check", "app"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("no known malware or vulnerabilities"));
    assert!(stdout(&output).contains("1 other release of this package is malware: 2.0.0"));

    let unresolved =
        json!({"name": "app", "version": null, "status": "version-unresolved", "hits": []});
    let (url, _requests) = serve(vec![(200, unresolved), (200, unlisted)]);
    let output = run(&folder.0, &url, &["check", "app@nope"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).contains("There is no such release"));
}

#[test]
fn checks_a_plugin_for_vulnerabilities_alone() {
    let answer = json!({"name": "form", "version": "1.0", "ecosystem": "wordpress-plugins", "status": "ok",
        "isNameUnconfirmed": true, "hits": []});
    let (url, requests) = serve(vec![(200, answer)]);
    let folder = Folder::new(&[]);

    let output = run(
        &folder.0,
        &url,
        &["check", "form@1.0", "-e", "wordpress-plugins"],
    );

    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).contains("Check the spelling"));
    assert!(
        requests
            .recv()
            .unwrap()
            .line
            .contains("ecosystem=wordpress-plugins")
    );
}
