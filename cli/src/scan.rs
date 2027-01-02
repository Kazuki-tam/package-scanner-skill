use serde_json::{Value, json};

use crate::args::{Connection, ScanOptions};
use crate::files::{self, Kind, Project, Selection, Skipped};
use crate::findings::{
    Finding, Lists, count, describe_package, format_findings, format_notices, list, list_findings,
    read_list,
};
use crate::request::{Client, RequestError};
use crate::text::{Style, paint, to_line};
use crate::{Outcome, SCHEMA_VERSION, print, print_json};

const MAX_LISTED_PACKAGES: usize = 5;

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

    eprintln!("Checking {} with PackageScanner", list_names(&project));
    let answer = analyze(&client, &mut project)?;
    check_coverage(&project, &answer)?;

    let lists = Lists {
        malware: read_list(&answer, "malware")?,
        vulnerabilities: read_list(&answer, "vulnerabilities")?,
    };
    let counted = answer["summary"]["vulnerabilityCount"].as_u64();
    if counted.is_some_and(|counted| counted > lists.vulnerabilities.len() as u64) {
        return Err(
            "The service counts more vulnerabilities than it lists, so they cannot be judged"
                .to_owned(),
        );
    }
    let assessment = &answer["assessment"];
    let findings = list_findings(&lists, assessment);
    let is_complete =
        project.skipped.is_empty() && is_complete(assessment, &project.private_scopes);
    let outcome = options.result.judge(&findings, is_complete);

    if options.result.json {
        print_json(&json!({
            "schemaVersion": SCHEMA_VERSION,
            "outcome": outcome.id(),
            "verdict": assessment["verdict"],
            "isComplete": is_complete,
            "files": project.files.iter().map(|file| json!({
                "kind": file.kind.field(),
                "path": file.path.to_string_lossy(),
            })).collect::<Vec<_>>(),
            "skippedFiles": project.skipped.iter().map(|file| json!({
                "path": file.path.to_string_lossy(),
                "reason": file.reason,
            })).collect::<Vec<_>>(),
            "report": answer,
        }))?;
    } else {
        print(&format_result(
            &answer,
            &findings,
            is_complete,
            outcome == Outcome::Failed,
        ))?;
    }
    Ok(outcome)
}

/// Whether everything was checked, apart from the packages that the project itself holds back as
/// private. Anything but a clear yes counts as a gap.
fn is_complete(assessment: &Value, private_scopes: &[String]) -> bool {
    if assessment["isComplete"] == true {
        return true;
    }
    let gaps: Vec<_> = list(&assessment["actions"])
        .iter()
        .filter(|action| is_gap(action["type"].as_str().unwrap_or_default()))
        .collect();
    !gaps.is_empty() && gaps.iter().all(|gap| is_private(gap, private_scopes))
}

/// Names the steps that are about a finding or an advice. A kind that the service adds later counts
/// as a gap, so that an old version of this program does not overlook it.
fn is_gap(kind: &str) -> bool {
    !matches!(
        kind,
        "replace-version" | "remove-package" | "no-fix-available" | "review-package"
    ) && !kind.starts_with("update-")
}

/// Whether a gap is only about packages in a private scope. One that comes from a private registry
/// is listed for its source instead.
fn is_private(gap: &Value, scopes: &[String]) -> bool {
    match gap["type"].as_str() {
        Some("check-privately") => true,
        Some("confirm-sources") => {
            let packages = list(&gap["packages"]);
            // The list is cut off when it is long, and the rest can be anything.
            let is_whole = gap["packageCount"].as_u64() == Some(packages.len() as u64);
            is_whole
                && !packages.is_empty()
                && packages
                    .iter()
                    .all(|package| scopes.iter().any(|scope| is_in_scope(package, scope)))
        }
        _ => false,
    }
}

/// `@acme` also covers `acme/*` of Composer and `acme-*` of PyPI, as in the service.
fn is_in_scope(package: &Value, scope: &str) -> bool {
    let name = package["name"].as_str().unwrap_or_default().to_lowercase();
    let scope = scope.to_lowercase();
    let owner = scope.trim_start_matches('@');
    match package["ecosystem"].as_str() {
        None | Some("npm") => name.starts_with(&format!("{scope}/")),
        Some("composer") => name.starts_with(&format!("{owner}/")),
        Some("pypi") => {
            let owner = owner.replace(['_', '.'], "-");
            name.replace(['_', '.'], "-")
                .starts_with(&format!("{owner}-"))
        }
        _ => false,
    }
}

fn warn_skipped(skipped: &Skipped) {
    eprintln!(
        "warning: {} was not scanned: {}",
        to_line(&skipped.path.display().to_string()),
        skipped.reason
    );
}

fn list_names(project: &Project) -> String {
    let names: Vec<_> = project
        .files
        .iter()
        .map(|file| file.path.display().to_string())
        .map(|name| to_line(name.strip_prefix("./").unwrap_or(&name)))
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
    let is_dropped =
        |file: &files::ProjectFile| file.is_guessed || file.kind == Kind::PythonVersion;
    if !is_python_refused || !project.files.iter().any(|file| file.is_guessed) {
        return Err(error.to_string());
    }
    let path = project
        .files
        .iter()
        .find(|file| file.is_guessed)
        .map(|file| file.path.clone());
    project.files.retain(|file| !is_dropped(file));
    let (Some(path), Some(manager)) = (path, files::find_manager(&project.files)) else {
        return Err(error.to_string());
    };
    project.manager = manager;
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

fn format_result(
    answer: &Value,
    findings: &[Finding],
    is_complete: bool,
    has_failed: bool,
) -> String {
    let mut output = format!("\n{}", format_findings(findings));
    let gaps = list_gaps(answer);
    if !gaps.is_empty() {
        output += &format!("{}\n", paint("Not everything was checked:", Style::Yellow));
        output += &format_lines(&gaps);
    }
    let advice = list_advice(answer);
    if !advice.is_empty() {
        output += &format!("{}\n", paint("Also look at:", Style::Yellow));
        output += &format_lines(&advice);
    }
    let notices = format_notices(list(&answer["vulnerabilities"]));
    if !notices.is_empty() {
        output += &format!("{notices}\n");
    }

    let total = answer["summary"]["total"].as_u64().unwrap_or_default() as usize;
    let accepted = list(&answer["vulnerabilities"])
        .iter()
        .filter(|entry| entry["accepted"].is_object())
        .count();
    let result = match (findings.len(), is_complete) {
        (0, true) => paint("No known malware or vulnerabilities", Style::Green),
        (0, false) => paint(
            "Nothing was found, but not everything was checked",
            Style::Yellow,
        ),
        (number, _) => paint(
            &format!("{} with findings", count(number, "package", "packages")),
            if has_failed {
                Style::Red
            } else {
                Style::Yellow
            },
        ),
    };
    output += &format!("{result}. {} scanned", count(total, "package", "packages"));
    if accepted > 0 {
        output += &format!(
            ", {} accepted",
            count(accepted, "vulnerability", "vulnerabilities")
        );
    }
    output + ".\n"
}

fn format_lines(lines: &[String]) -> String {
    let lines: String = lines.iter().map(|line| format!("  - {line}\n")).collect();
    lines + "\n"
}

/// What could not be checked, and what to do about it.
fn list_gaps(answer: &Value) -> Vec<String> {
    let mut gaps = Vec::new();
    for action in list(&answer["assessment"]["actions"]) {
        let packages = || describe_packages(action);
        let kind = action["type"].as_str().unwrap_or_default();
        gaps.push(match kind {
            "analyze-lockfile" => "The file seems to name only the direct dependencies. Scan a lockfile, or a requirements.txt made by `uv export` or pip-compile.".to_owned(),
            "confirm-packages" => format!("The registry does not confirm {}. Check the names before you install them.", packages()),
            "confirm-sources" => format!("Not from the public registry, so nothing is known: {}", packages()),
            "check-privately" => format!("Private, so they were not looked up: {}", packages()),
            "resolve-versions" => format!("No exact version: {}", packages()),
            "scan-again" => "A source did not answer. Scan again later.".to_owned(),
            _ if kind.starts_with("declare-") => {
                format!("The declared version could not be judged: {}", describe_declaration(action))
            }
            _ if is_gap(kind) => format!(
                "Something that this version does not know ({}). Update package-scanner-cli.",
                to_line(kind)
            ),
            _ => continue,
        });
    }
    gaps
}

/// What is no finding in a package, but should be looked at.
fn list_advice(answer: &Value) -> Vec<String> {
    let mut advice = Vec::new();
    for action in list(&answer["assessment"]["actions"]) {
        let kind = action["type"].as_str().unwrap_or_default();
        if kind == "review-package" {
            let signals: Vec<_> = list(&action["signals"])
                .iter()
                .filter_map(Value::as_str)
                .map(|signal| to_line(signal).replace('-', " "))
                .collect();
            advice.push(format!(
                "{}: {}",
                describe_package(action),
                signals.join(", ")
            ));
        } else if matches!(
            kind,
            "update-node"
                | "update-php"
                | "update-python"
                | "update-wordpress"
                | "update-package-manager"
        ) {
            let target = ["targetVersion", "safeRange"]
                .iter()
                .find_map(|name| action[*name].as_str());
            let target = target.map_or(String::new(), |it| format!(", use {}", to_line(it)));
            advice.push(format!(
                "{} is outdated or not fixed to a safe version{target}",
                describe_declaration(action)
            ));
        }
    }
    for entry in list(&answer["unusedAcceptances"]) {
        let id = to_line(entry["id"].as_str().unwrap_or_default());
        advice.push(if entry["status"] == "expired" {
            format!("The acceptance of {id} has expired, so it counts again")
        } else {
            format!("The acceptance of {id} matches no finding, and can be removed")
        });
    }
    advice
}

/// Such as `Node.js 18 (engines.node)`.
fn describe_declaration(action: &Value) -> String {
    let kind = action["type"].as_str().unwrap_or_default();
    let name = match kind
        .trim_start_matches("update-")
        .trim_start_matches("declare-")
        .trim_end_matches("-version")
    {
        "node" => "Node.js".to_owned(),
        "php" => "PHP".to_owned(),
        "python" => "Python".to_owned(),
        "wordpress" => "WordPress".to_owned(),
        _ => to_line(action["name"].as_str().unwrap_or("the package manager")),
    };
    let value = to_line(action["value"].as_str().unwrap_or_default());
    let place = action["field"].as_str().or(action["source"].as_str());
    match place {
        Some(place) => format!("{name} {value} ({})", to_line(place)),
        None => format!("{name} {value}"),
    }
}

fn describe_packages(action: &Value) -> String {
    let packages = list(&action["packages"]);
    let names: Vec<_> = packages
        .iter()
        .take(MAX_LISTED_PACKAGES)
        .map(describe_package)
        .collect();
    let total = action["packageCount"]
        .as_u64()
        .map_or(packages.len(), |total| total as usize);
    let remaining = total.saturating_sub(names.len());
    if remaining > 0 {
        format!("{} and {remaining} more", names.join(", "))
    } else {
        names.join(", ")
    }
}
