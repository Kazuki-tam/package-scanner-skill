//! Shows what is saved in the projects of a team.

use std::path::Path;

use serde_json::{Value, json};

use crate::account::Session;
use crate::args::{Connection, ProjectsOptions, StatusOptions};
use crate::findings::{count, list, token};
use crate::output::{SCHEMA_VERSION, print, print_json};
use crate::project_file::{self, is_project, read_private_scopes, read_project};
use crate::report::Report;
use crate::request::Client;
use crate::text::{Style, paint, to_line};
use crate::{Failure, Outcome};

pub fn run(options: &StatusOptions, connection: &Connection) -> Result<Outcome, Failure> {
    let here = Path::new(".");
    let (project, private_scopes) = match &options.project {
        Some(project) if is_project(project) => (project.clone(), Vec::new()),
        Some(_) => {
            return Err(Failure::Other(
                "The project must look like team-id/project-id".to_owned(),
            ));
        }
        None => (find_project(here)?, read_private_scopes([here])?),
    };
    let client = connection.open_for_teams()?;
    let answer = read_latest(&Session::open(&client)?, &project)?;
    show(options, &answer, &private_scopes)
}

pub fn list_projects(
    options: &ProjectsOptions,
    connection: &Connection,
) -> Result<Outcome, Failure> {
    let client: Client = connection.open_for_teams()?;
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

fn find_project(directory: &Path) -> Result<String, String> {
    read_project(directory)?.ok_or_else(|| {
        format!(
            "No {} here names a project. Name one, such as `pkscan status team-id/project-id`. `pkscan projects` lists them.",
            project_file::NAME
        )
    })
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
        format!("No scan is saved yet\n{}\n", text(&project["url"]))
    };
    let changes = &answer["changes"];
    if changes.is_object() {
        output += &format!(
            "Since the scan before: {} new, {} solved\n",
            count(list(&changes["appeared"]).len(), "finding", "findings"),
            list(&changes["resolved"]).len()
        );
    }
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

    use super::{describe_scan, find_project, format_projects, read_latest, show};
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
        assert!(describe_scan(&answer).contains("No scan is saved yet\nhttps://x.example/p\n"));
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
        let error = find_project(&folder).unwrap_err();
        assert!(error.contains("No .package-scanner.json here names a project"));
        std::fs::write(&file, r#"{"project":"acme/web"}"#).unwrap();
        assert_eq!(find_project(&folder.join("app")).unwrap(), "acme/web");
        std::fs::write(&file, r#"{"project":"acme/web?x"}"#).unwrap();
        assert!(
            find_project(&folder)
                .unwrap_err()
                .contains("must look like")
        );
        std::fs::remove_dir_all(folder).unwrap();
    }
}
