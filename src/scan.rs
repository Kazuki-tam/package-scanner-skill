//! Scans the lockfiles of a project.

use serde_json::{Value, json};

use crate::account::{self, Session};
use crate::args::{Connection, ScanOptions};
use crate::files::{self, Project, Selection, Skipped};
use crate::findings::list;
use crate::output::{SCHEMA_VERSION, print, print_json, tell};
use crate::report::Report;
use crate::request::{Client, RequestError, SaveTarget};
use crate::save::{
    HOW_TO_GO_ON, Save, describe_target, find_target, prepare_save, read_saved, refuse_gaps,
};
use crate::text::to_line;
use crate::{Failure, Outcome};

pub fn run(options: &ScanOptions, connection: &Connection) -> Result<Outcome, Failure> {
    let project = files::collect(&Selection {
        directory: options.directory.clone(),
        lockfiles: options.lockfile.clone(),
        package_json: options.package_json.clone(),
        wordpress_plugins: options.wordpress_plugins.clone(),
        wordpress_themes: options.wordpress_themes.clone(),
        dockerfile: options.dockerfile.clone(),
        accepted_vulnerabilities: options.accepted_vulnerabilities.clone(),
    })?;
    for skipped in &project.skipped {
        warn_skipped(skipped);
    }
    let target = options.save.then(|| find_target(options)).transpose()?;
    if let Some(target) = &target {
        refuse_gaps(target, &project)?;
    }
    let client = match target {
        Some(_) => connection.open_for_teams()?,
        None => connection.open()?,
    };
    if options.dry_run {
        print(&describe_files(&project, target.as_ref()))?;
        return Ok(Outcome::Passed);
    }
    let way = match target {
        Some(target) => {
            let session = Session::open(&client)?;
            prepare_save(&session, &target)?;
            Way::Save(session, target)
        }
        None => Way::Check(&client),
    };
    scan(options, project, &way)
}

/// What to do with the files.
enum Way<'a> {
    Check(&'a Client),
    Save(Session<'a>, SaveTarget),
}

impl Way<'_> {
    fn send(&self, project: &mut Project) -> Result<(Value, Option<Save>), Failure> {
        match self {
            Way::Check(client) => {
                let answer = send(project, |project| client.analyze(project))
                    .map_err(|error| error.to_string())?;
                Ok((answer, None))
            }
            Way::Save(session, target) => {
                let save = |project: &Project| session.save(project, target);
                let answer = if target.must_be_complete {
                    save(project).map_err(|error| match error {
                        error if is_python_refused(&error) && project.has_guessed() => {
                            Failure::Other(format!("{error}. {HOW_TO_GO_ON}"))
                        }
                        error => account::to_failure(error),
                    })?
                } else {
                    send(project, save).map_err(account::to_failure)?
                };
                let (report, save) = read_saved(answer, target)?;
                Ok((report, Some(save)))
            }
        }
    }
}

fn scan(options: &ScanOptions, mut project: Project, way: &Way) -> Result<Outcome, Failure> {
    tell(&format!(
        "Checking {} with PackageScanner",
        list_names(&project)
    ));
    let (answer, save) = way.send(&mut project)?;
    check_coverage(&project, &answer)?;
    if save.is_some() && !project.skipped.is_empty() {
        tell("warning: The saved scan does not say what was not scanned");
    }

    let mut report = Report::read(&answer, &project.private_scopes)?;
    report.is_complete &= project.skipped.is_empty();
    let outcome = match options.result.judge(&report.findings, report.is_complete) {
        // Somebody who asked to save has to know, also when nothing was found.
        Outcome::Passed if save.as_ref().is_some_and(|save| !save.is_done()) => Outcome::Incomplete,
        outcome => outcome,
    };

    if options.result.json {
        let mut result = json!({
            "schemaVersion": SCHEMA_VERSION,
            "outcome": outcome.id(),
            "verdict": report.verdict(),
            "isComplete": report.is_complete,
            "files": project.files.iter().map(|file| json!({
                "kind": file.kind.field(),
                "path": file.path.to_string_lossy(),
            })).collect::<Vec<_>>(),
            "skippedFiles": project.skipped.iter().map(|file| json!({
                "path": file.path.to_string_lossy(),
                "reason": file.reason,
            })).collect::<Vec<_>>(),
        });
        if let Some(save) = save {
            result["save"] = save.to_json();
        }
        // Handed over, and not copied, because it can have megabytes.
        result["report"] = answer;
        print_json(&result)?;
    } else {
        let mut output = report.format(outcome == Outcome::Failed);
        if let Some(save) = save {
            output += &save.format();
        }
        print(&output)?;
    }
    Ok(outcome)
}

fn warn_skipped(skipped: &Skipped) {
    tell(&format!(
        "warning: {} was not scanned: {}",
        skipped.path.display(),
        skipped.reason
    ));
}

fn list_names(project: &Project) -> String {
    let names: Vec<_> = project
        .files
        .iter()
        .map(|file| file.path.display().to_string())
        .collect();
    names.join(", ")
}

fn describe_files(project: &Project, target: Option<&SaveTarget>) -> String {
    let mut output = String::from("These files would be sent:\n");
    for file in &project.files {
        output += &format!(
            "  {} ({}, {} bytes)\n",
            to_line(&file.path.display().to_string()),
            file.kind.field(),
            file.content.len()
        );
    }
    if !project.private_scopes.is_empty() {
        output += &format!("Private scopes: {}\n", project.private_scopes.join(", "));
    }
    if let Some(target) = target {
        output += &format!("The scan would be saved in {}\n", describe_target(target));
    }
    output
}

/// A requirements.txt that nobody named can be about something else than the app. So one that the
/// service cannot read must not fail the scan of the other files.
fn send(
    project: &mut Project,
    send: impl Fn(&Project) -> Result<Value, RequestError>,
) -> Result<Value, RequestError> {
    let error = match send(project) {
        Err(error) if is_python_refused(&error) => error,
        result => return result,
    };
    let Some(path) = project.drop_guessed() else {
        return Err(error);
    };
    let answer = send(project)?;
    let skipped = Skipped {
        path,
        reason: format!(
            "{error}. To leave it out on purpose, name the other lockfiles with --lockfile"
        ),
    };
    warn_skipped(&skipped);
    project.skipped.push(skipped);
    Ok(answer)
}

fn is_python_refused(error: &RequestError) -> bool {
    matches!(error, RequestError::Refused { code, .. }
        if code == "INVALID_PYTHON_FILE" || code == "INVALID_LOCKFILE")
}

fn check_coverage(project: &Project, answer: &Value) -> Result<(), String> {
    let ecosystems = list(&answer["ecosystems"]);
    for file in &project.files {
        if let Some(ecosystem) = file.kind.ecosystem()
            && !ecosystems.iter().any(|it| it == ecosystem)
        {
            return Err(format!("The service did not check {}", file.path.display()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use clap::Parser;
    use serde_json::{Value, json};

    use super::{Project, ScanOptions, Way, files, scan};
    use crate::account::Session;
    use crate::args::{Arguments, Command};
    use crate::files::{Selection, Skipped};
    use crate::request::{Client, SaveTarget};
    use crate::save::{prepare_save, refuse_gaps};
    use crate::test_server::serve;
    use crate::{Failure, Outcome};

    fn options(arguments: &[&str]) -> ScanOptions {
        let arguments = [&["pkscan", "scan", "--save"], arguments].concat();
        match Arguments::parse_from(arguments).command {
            Command::Scan(options) => *options,
            _ => unreachable!(),
        }
    }

    fn collect() -> Project {
        // One for each call, because the tests run at the same time.
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("pkscan-save-{}-{count}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(folder.join(".git")).unwrap();
        std::fs::write(folder.join("package-lock.json"), "{}").unwrap();
        let project = files::collect(&Selection {
            directory: folder.clone(),
            ..Selection::default()
        })
        .unwrap();
        std::fs::remove_dir_all(folder).unwrap();
        project
    }

    fn connect(url: &str) -> Client {
        Client::new(url, Duration::from_secs(10)).unwrap()
    }

    fn target(is_before_merge: bool) -> SaveTarget {
        SaveTarget {
            project: "acme/web".to_owned(),
            is_before_merge,
            must_be_complete: !is_before_merge,
        }
    }

    fn report() -> Value {
        json!({
            "summary": {"total": 1, "malwareCount": 0, "vulnerabilityCount": 0},
            "ecosystems": ["npm"],
            "malware": [],
            "vulnerabilities": [],
            "assessment": {"verdict": "clear", "isComplete": true, "actions": []},
        })
    }

    #[test]
    fn saves_the_scan_with_the_login() {
        for (is_before_merge, json) in [(true, false), (false, true)] {
            let (url, requests) = serve(vec![(
                200,
                json!({"scan": {"url": "https://x.example/s"}, "refusal": null,
                    "changes": {"appeared": [], "resolved": [{}]}, "report": report()}),
            )]);
            let client = connect(&url);
            let way = Way::Save(Session::for_tests(&client), target(is_before_merge));
            let options = options(if json { &["--json"] } else { &[] });

            assert_eq!(scan(&options, collect(), &way).unwrap(), Outcome::Passed);

            let request = requests.recv().unwrap();
            assert!(request.line.starts_with(&format!(
                "POST /api/mcp/teams/v1/projects/acme/web/scans?isBeforeMerge={is_before_merge}&manager=npm "
            )), "{}", request.line);
            assert_eq!(request.authorization, "Bearer access");
            assert!(request.body.contains("name=\"lockfile\""));
        }
    }

    #[test]
    fn does_not_pass_when_the_scan_could_not_be_saved() {
        let refusal = json!({"code": "STORAGE_FULL", "message": "The space is used up."});
        for json in [false, true] {
            let (url, _requests) = serve(vec![(
                200,
                json!({"scan": null, "refusal": refusal, "changes": null, "report": report()}),
            )]);
            let client = connect(&url);
            let way = Way::Save(Session::for_tests(&client), target(true));
            let options = options(if json {
                &["--json"]
            } else {
                &["--allow-incomplete"]
            });
            assert_eq!(
                scan(&options, collect(), &way).unwrap(),
                Outcome::Incomplete
            );
        }

        // An answer that says neither is no success.
        let (url, _requests) = serve(vec![(200, json!({"report": report()}))]);
        let client = connect(&url);
        let way = Way::Save(Session::for_tests(&client), target(true));
        assert!(scan(&options(&[]), collect(), &way).is_err());

        let (url, _requests) = serve(vec![(403, json!({"code": "NOT_GRANTED", "message": "No"}))]);
        let client = connect(&url);
        let way = Way::Save(Session::for_tests(&client), target(true));
        assert!(matches!(
            scan(&options(&[]), collect(), &way),
            Err(Failure::LoginNeeded(_))
        ));
    }

    #[test]
    fn sends_no_file_before_it_is_clear_that_it_can_be_saved() {
        let account = |can_save: bool| {
            (
                200,
                json!({"account": {"name": "Alice"}, "canSave": can_save}),
            )
        };
        let projects = |project: &str, can_save: bool| {
            (
                200,
                json!({"projects": [{"project": project, "name": "Web", "canSave": can_save}]}),
            )
        };

        let (url, _requests) = serve(vec![account(true), projects("acme/web", true)]);
        let client = connect(&url);
        prepare_save(&Session::for_tests(&client), &target(false)).unwrap();

        let (url, _requests) = serve(vec![account(false)]);
        let client = connect(&url);
        let failure = prepare_save(&Session::for_tests(&client), &target(true));
        assert!(matches!(failure, Err(Failure::LoginNeeded(it)) if it.contains("--allow-save")));

        let (url, _requests) = serve(vec![account(true), projects("acme/api", true)]);
        let client = connect(&url);
        let failure = prepare_save(&Session::for_tests(&client), &target(true));
        assert!(
            matches!(failure, Err(Failure::Other(it)) if it.contains("There is no project acme/web"))
        );

        // Somebody who can only view the team.
        let (url, _requests) = serve(vec![account(true), projects("acme/web", false)]);
        let client = connect(&url);
        let failure = prepare_save(&Session::for_tests(&client), &target(true));
        assert!(
            matches!(failure, Err(Failure::Other(it)) if it.contains("can only view the team"))
        );
    }

    /// The project would show a clean state, and nobody could see what is missing from it.
    #[test]
    fn saves_no_gaps_as_the_state_of_the_main_branch() {
        let mut project = collect();
        refuse_gaps(&target(false), &project).unwrap();
        project.skipped.push(Skipped {
            path: PathBuf::from("yarn.lock"),
            reason: "two".to_owned(),
        });
        refuse_gaps(&target(true), &project).unwrap();
        let error = refuse_gaps(&target(false), &project).unwrap_err();
        assert!(error.contains("--allow-incomplete"));

        // Nor does it leave out a file that the service cannot read.
        let (url, requests) = serve(vec![(
            400,
            json!({"code": "INVALID_PYTHON_FILE", "message": "No packages"}),
        )]);
        let client = connect(&url);
        let way = Way::Save(Session::for_tests(&client), target(false));
        let mut project = collect();
        project.files[0].is_guessed = true;
        let failure = scan(&options(&["--main"]), project, &way);
        assert!(matches!(failure, Err(Failure::Other(it)) if it.contains("--allow-incomplete")));
        assert_eq!(requests.iter().count(), 1);
    }
}
