//! Scans the lockfiles of a project.

use serde_json::{Value, json};

use crate::Outcome;
use crate::args::{Connection, ScanOptions};
use crate::files::{self, Project, Selection, Skipped};
use crate::findings::list;
use crate::output::{SCHEMA_VERSION, print, print_json, tell};
use crate::report::Report;
use crate::request::{Client, RequestError};
use crate::text::to_line;

pub fn run(options: &ScanOptions, connection: &Connection) -> Result<Outcome, String> {
    let mut project = files::collect(&Selection {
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
    let client = connection.open()?;
    if options.dry_run {
        print(&describe_files(&project))?;
        return Ok(Outcome::Passed);
    }

    tell(&format!(
        "Checking {} with PackageScanner",
        list_names(&project)
    ));
    let answer = analyze(&client, &mut project)?;
    check_coverage(&project, &answer)?;

    let mut report = Report::read(&answer, &project.private_scopes)?;
    report.is_complete &= project.skipped.is_empty();
    let outcome = options.result.judge(&report.findings, report.is_complete);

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
        // Handed over, and not copied, because it can have megabytes.
        result["report"] = answer;
        print_json(&result)?;
    } else {
        print(&report.format(outcome == Outcome::Failed))?;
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

fn describe_files(project: &Project) -> String {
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
    output
}

/// A requirements.txt that nobody named can be about something else than the app. So one that the
/// service cannot read must not fail the scan of the other files.
fn analyze(client: &Client, project: &mut Project) -> Result<Value, String> {
    let error = match client.analyze(project) {
        Ok(answer) => return Ok(answer),
        Err(error) => error,
    };
    let is_python_refused = matches!(&error, RequestError::Refused { code, .. }
        if code == "INVALID_PYTHON_FILE" || code == "INVALID_LOCKFILE");
    if !is_python_refused {
        return Err(error.to_string());
    }
    let Some(path) = project.drop_guessed() else {
        return Err(error.to_string());
    };
    let answer = client.analyze(project).map_err(|error| error.to_string())?;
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
