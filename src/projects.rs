//! The projects of a team: what is saved in them, and which one this directory belongs to.

use std::path::Path;

use serde_json::{Value, json};

use crate::account::Session;
use crate::args::{Connection, InitOptions, ProjectsOptions, StatusOptions};
use crate::files::{Selection, collect};
use crate::findings::{count, list, token};
use crate::output::{SCHEMA_VERSION, print, print_json, tell};
use crate::project_file::{
    NAME, read_own_project, read_private_scopes, require_project, write_project,
};
use crate::report::Report;
use crate::save::describe_changes;
use crate::text::{Style, paint, to_line};
use crate::{Failure, Outcome};

pub fn show_status(options: &StatusOptions, connection: &Connection) -> Result<Outcome, Failure> {
    let here = Path::new(".");
    let project = match &options.project {
        Some(project) => project.clone(),
        None => require_project(here)?,
    };
    // Those of this directory say nothing about another project, and neither does a broken file.
    let own_project = read_own_project(here).ok().flatten();
    let private_scopes = if own_project.as_ref() == Some(&project) {
        read_private_scopes([here])?
    } else {
        Vec::new()
    };
    let client = connection.open_for_teams()?;
    let answer = read_latest(&Session::open(&client)?, &project)?;
    show(options, &answer, &private_scopes)
}

pub fn init(options: &InitOptions, connection: &Connection) -> Result<Outcome, Failure> {
    let client = connection.open_for_teams()?;
    let project = find_project(&Session::open(&client)?, &options.project)?;
    let here = Path::new(".");
    write_project(here, &options.project)?;
    print(&format!("{NAME} now names the project {}\n", project.name))?;
    if let Some(reason) = find_obstacle(here) {
        tell(&format!(
            "warning: There is nothing to scan here yet. {reason}"
        ));
    }
    Ok(Outcome::Passed)
}

/// Why nothing can be scanned here yet. The project belongs to the lockfile next to its file, so this
/// can be the wrong directory.
fn find_obstacle(directory: &Path) -> Option<String> {
    let selection = Selection {
        directory: directory.to_owned(),
        ..Selection::default()
    };
    collect(&selection).err()
}

pub struct ListedProject {
    /// Such as `Web (acme/web)`.
    pub name: String,
    /// Whether the person may save there, and allowed pkscan to.
    pub can_save: bool,
}

/// Fails when there is no such project in a team of the person.
pub fn find_project(session: &Session, project: &str) -> Result<ListedProject, Failure> {
    let answer = session.get("/projects")?;
    list(&answer["projects"])
        .iter()
        .find(|it| it["project"] == project)
        .map(|it| {
            let name = it["name"].as_str().map(to_line).unwrap_or_default();
            ListedProject {
                name: format!("{name} ({project})"),
                can_save: it["canSave"] == true,
            }
        })
        .ok_or_else(|| {
            Failure::Other(format!(
                "There is no project {project}, or you are not in its team. `pkscan projects` lists yours."
            ))
        })
}

pub fn show_all(options: &ProjectsOptions, connection: &Connection) -> Result<Outcome, Failure> {
    let client = connection.open_for_teams()?;
    let answer = Session::open(&client)?.get("/projects")?;
    if options.json {
        print_json(&json!({
            "schemaVersion": SCHEMA_VERSION,
            "teams": answer["teams"],
            "projects": answer["projects"],
        }))?;
    } else {
        print(&format_projects(&answer))?;
    }
    Ok(Outcome::Passed)
}

fn read_latest(session: &Session, project: &str) -> Result<Value, Failure> {
    session.get(&format!("/projects/{project}/latest"))
}

fn show(
    options: &StatusOptions,
    answer: &Value,
    private_scopes: &[String],
) -> Result<Outcome, Failure> {
    let has_scan = answer["scan"].is_object();
    let report = has_scan
        .then(|| Report::read(&answer["report"], private_scopes))
        .transpose()?;
    // Without a scan, nothing is known.
    let outcome = report.as_ref().map_or(Outcome::Incomplete, |report| {
        options.result.judge(&report.findings, report.is_complete)
    });
    if options.result.json {
        print_json(&json!({
            "schemaVersion": SCHEMA_VERSION,
            "outcome": outcome.id(),
            "verdict": report.as_ref().map(Report::verdict),
            "isComplete": report.as_ref().is_some_and(|report| report.is_complete),
            "project": answer["project"],
            "scan": answer["scan"],
            "scansBeforeMerge": answer["scansBeforeMerge"],
            "changes": answer["changes"],
            "report": answer["report"],
        }))?;
    } else {
        let mut output = describe_scan(answer);
        if let Some(report) = report {
            output += &report.format(outcome == Outcome::Failed);
        }
        print(&output)?;
    }
    Ok(outcome)
}

fn describe_scan(answer: &Value) -> String {
    let text = |value: &Value| value.as_str().map(to_line).unwrap_or_default();
    let project = &answer["project"];
    let scan = &answer["scan"];
    let mut output = format!(
        "{} of {} ({})\n",
        paint(&text(&project["name"]), Style::Bold),
        text(&project["team"]),
        text(&project["project"])
    );
    output += &if scan.is_object() {
        format!(
            "Scanned on {}\n{}\n",
            to_date(&scan["scannedAt"]),
            text(&scan["url"])
        )
    } else {
        format!(
            "No scan of the main branch is saved yet\n{}\n",
            text(&project["url"])
        )
    };
    output += &describe_changes(&answer["changes"]);
    let waiting = list(&answer["scansBeforeMerge"]).len();
    if waiting > 0 {
        output += &format!(
            "{} of changes that were not merged yet\n",
            count(waiting, "scan", "scans")
        );
    }
    output
}

fn format_projects(answer: &Value) -> String {
    let projects = list(&answer["projects"]);
    if projects.is_empty() {
        return "Your teams have no project yet\n".to_owned();
    }
    projects.iter().map(describe_project).collect()
}

fn describe_project(project: &Value) -> String {
    let latest = &project["latest"];
    let state = if latest.is_object() {
        let malware = latest["malwareCount"].as_u64().unwrap_or_default() as usize;
        let vulnerabilities = latest["vulnerabilityCount"].as_u64().unwrap_or_default() as usize;
        format!(
            "{malware} malware, {}, {}",
            count(vulnerabilities, "vulnerability", "vulnerabilities"),
            to_date(&latest["scannedAt"])
        )
    } else {
        "no scan yet".to_owned()
    };
    format!(
        "{}  {} ({state})\n",
        paint(
            token(&project["project"]).unwrap_or("(unreadable ID)"),
            Style::Bold
        ),
        project["name"].as_str().map(to_line).unwrap_or_default(),
    )
}

/// Such as `2027-01-02 14:04 UTC`.
fn to_date(value: &Value) -> String {
    let date = value.as_str().map(to_line).unwrap_or_default();
    match (date.get(..10), date.get(11..16)) {
        (Some(day), Some(time)) => format!("{day} {time} UTC"),
        _ => "an unknown day".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{
        describe_scan, find_obstacle, format_projects, read_latest, require_project, show,
        write_project,
    };
    use crate::Outcome;
    use crate::account::Session;
    use crate::args::{FailOn, ResultOptions, StatusOptions};
    use crate::request::Client;
    use crate::test_server::serve;

    fn options(json: bool) -> StatusOptions {
        StatusOptions {
            project: None,
            result: ResultOptions {
                fail_on: FailOn::High,
                allow_incomplete: false,
                json,
            },
        }
    }

    fn answer() -> Value {
        json!({
            "project": {"project": "acme/web", "name": "Web\u{1b}[2J", "team": "Acme", "url": "https://x.example/p"},
            "scan": {"scannedAt": "2027-01-02T14:04:05.000Z", "url": "https://x.example/s"},
            "scansBeforeMerge": [{}],
            "changes": {"appeared": [{}], "resolved": []},
            "report": {
                "summary": {"total": 1, "malwareCount": 0, "vulnerabilityCount": 1},
                "malware": [],
                "vulnerabilities": [{"packageName": "old", "version": "1.0.0", "vulnId": "GHSA-1", "severity": "HIGH"}],
                "assessment": {"verdict": "vulnerable", "isComplete": true, "actions": []},
            },
        })
    }

    #[test]
    fn reads_and_judges_the_latest_scan() {
        let (url, requests) = serve(vec![(200, answer())]);
        let client = Client::new(&url, std::time::Duration::from_secs(10)).unwrap();
        let answer = read_latest(&Session::for_tests(&client), "acme/web").unwrap();
        assert!(
            requests
                .recv()
                .unwrap()
                .line
                .starts_with("GET /api/mcp/teams/v1/projects/acme/web/latest ")
        );
        for json in [false, true] {
            let outcome = show(&options(json), &answer, &[]).unwrap();
            assert_eq!(outcome, Outcome::Failed);
        }
        let text = describe_scan(&answer);
        assert!(text.contains("Web [2J"), "{text}");
        assert!(text.contains(
            " of Acme (acme/web)\nScanned on 2027-01-02 14:04 UTC\nhttps://x.example/s\n"
        ));
        assert!(text.contains("Since the scan before: 1 finding new, 0 solved\n"));
        assert!(text.contains("1 scan of changes that were not merged yet\n"));
    }

    #[test]
    fn does_not_take_a_project_without_a_scan_for_a_clean_one() {
        let mut answer = answer();
        for name in ["scan", "changes", "report"] {
            answer[name] = Value::Null;
        }
        for json in [false, true] {
            let outcome = show(&options(json), &answer, &[]).unwrap();
            assert_eq!(outcome, Outcome::Incomplete);
        }
        assert!(
            describe_scan(&answer)
                .contains("No scan of the main branch is saved yet\nhttps://x.example/p\n")
        );
        // An answer without its report is not a clean one either.
        answer["scan"] = json!({});
        assert!(show(&options(false), &answer, &[]).is_err());
    }

    #[test]
    fn lists_the_projects() {
        let projects = json!({"projects": [
            {"project": "acme/web", "name": "Web", "latest":
                {"scannedAt": "2027-01-02T14:04:05.000Z", "malwareCount": 0, "vulnerabilityCount": 2}},
            {"project": "acme/api", "name": "API", "latest": null},
        ]});
        let text = format_projects(&projects);
        assert!(text.contains("  Web (0 malware, 2 vulnerabilities, 2027-01-02 14:04 UTC)\n"));
        assert!(text.contains("  API (no scan yet)\n"));
        assert_eq!(
            format_projects(&json!({})),
            "Your teams have no project yet\n"
        );
    }

    #[test]
    fn says_how_to_name_a_project() {
        let folder = std::env::temp_dir().join(format!("pkscan-status-{}", std::process::id()));
        std::fs::create_dir_all(folder.join(".git")).unwrap();
        std::fs::create_dir_all(folder.join("app")).unwrap();
        let file = folder.join(".package-scanner.json");
        let error = require_project(&folder).unwrap_err();
        assert!(error.contains("Run `pkscan init team-id/project-id` there"));
        std::fs::write(&file, r#"{"privateScopes":["@acme"]}"#).unwrap();
        write_project(&folder, "acme/web").unwrap();
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "{\n  \"privateScopes\": [\n    \"@acme\"\n  ],\n  \"project\": \"acme/web\"\n}\n"
        );
        assert_eq!(require_project(&folder).unwrap(), "acme/web");
        // In a monorepo, the one above can belong to another app.
        let error = require_project(&folder.join("app")).unwrap_err();
        assert!(error.contains("One above names acme/web"));

        // Another project is not replaced.
        write_project(&folder, "acme/web").unwrap();
        let obstacle = find_obstacle(&folder).unwrap();
        assert!(obstacle.contains("No lockfile found"), "{obstacle}");
        std::fs::write(folder.join("package-lock.json"), "{}").unwrap();
        assert_eq!(find_obstacle(&folder), None);
        let error = write_project(&folder, "acme/api").unwrap_err();
        assert!(error.contains("names the project acme/web"));

        std::fs::write(&file, r#"{"project":"acme/web?x"}"#).unwrap();
        assert!(
            require_project(&folder)
                .unwrap_err()
                .contains("must look like")
        );

        // What somebody else put there must not lead to a file outside.
        #[cfg(unix)]
        {
            let outside = folder.join("settings.json");
            std::fs::write(&outside, "{}").unwrap();
            std::fs::remove_file(&file).unwrap();
            std::os::unix::fs::symlink(&outside, &file).unwrap();
            let error = write_project(&folder, "acme/web").unwrap_err();
            assert!(error.contains("which is a link"));
            assert_eq!(std::fs::read_to_string(&outside).unwrap(), "{}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
