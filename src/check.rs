use std::path::Path;

use serde_json::{Value, json};

use crate::Outcome;
use crate::args::{CheckOptions, Connection, Ecosystem};
use crate::findings::{
    Finding, Lists, count, describe_package, format_findings, format_notices, list, list_findings,
    read_list,
};
use crate::output::{SCHEMA_VERSION, print, print_json};
use crate::project_file::read_private_scopes;
use crate::request::{Client, RequestError};
use crate::scopes::is_private;
use crate::text::{Style, paint, to_line, to_token};

const MAX_LISTED_VERSIONS: usize = 10;

pub fn run(options: &CheckOptions, connection: &Connection) -> Result<Outcome, String> {
    let (name, version) = split_package(&options.package)?;
    let is_wordpress = options.ecosystem.is_some_and(Ecosystem::is_wordpress);
    if is_wordpress && version.is_none() {
        return Err(
            "A plugin or a theme of WordPress needs a version, as in contact-form-7@5.3.1"
                .to_owned(),
        );
    }

    refuse_private(name, options.ecosystem)?;

    let client = connection.open()?;
    let ask = |path: &str, version: Option<&str>| {
        let mut query = vec![("name", name)];
        query.extend(version.map(|version| ("version", version)));
        query.extend(options.ecosystem.map(|it| ("ecosystem", it.id())));
        client.get(path, &query).map_err(|error| error.to_string())
    };

    let vulnerabilities = ask("/package/vulnerabilities", version)?;
    let hits = read_list(&vulnerabilities, "hits")?;
    let is_resolved = vulnerabilities["status"] != "version-unresolved";
    // The release that the version leads to, so that both answers are about the same one.
    let release = vulnerabilities["version"].as_str().filter(|_| is_resolved);

    // A release that was taken down leads nowhere, but the list of malware still has it.
    let checked = release.or(version);
    let mut malware = if is_wordpress {
        Value::Null
    } else {
        ask("/malware-db/search", checked)?
    };
    // For a tag or a range, the service names every entry of the package. Which one it leads to is
    // not known, unless all releases are malware.
    let mut others = Value::Null;
    if version.is_some() && !is_resolved && !is_wordpress {
        let hits = read_list(&malware, "hits")?;
        let (matching, rest): (Vec<Value>, Vec<Value>) =
            hits.iter().cloned().partition(|hit| hit["version"] == "*");
        others = malware.clone();
        others["hits"] = Value::from(rest);
        malware["hits"] = Value::from(matching);
    }
    let malware_hits = match &malware {
        Value::Null => &[],
        answer => read_list(answer, "hits")?,
    };
    // Somebody who names no version may get another release than the latest one.
    if !is_wordpress && version.is_none() && release.is_some() && malware_hits.is_empty() {
        others = ask("/malware-db/search", None)?;
    }
    // The service does not tell whether an exact release exists, such as one that an agent made up.
    let is_confirmed = match (version, release) {
        (Some(_), Some(release)) if !is_wordpress && malware_hits.is_empty() => {
            is_published(&client, name, release, options.ecosystem)?
        }
        _ => true,
    };

    let listed: Vec<Value> = malware_hits
        .iter()
        .map(|hit| {
            json!({
                "packageName": vulnerabilities["name"],
                "version": release.map_or_else(|| hit["version"].clone(), Value::from),
                "ecosystem": vulnerabilities["ecosystem"],
            })
        })
        .collect();
    let findings = list_findings(
        &Lists {
            malware: &listed,
            vulnerabilities: hits,
        },
        &Value::Null,
    );
    let mut gaps = list_gaps(&vulnerabilities, &malware, &others);
    if !is_confirmed {
        gaps.push(
            "The registry does not confirm that there is such a release. Check the name and the version before you install it.".to_owned(),
        );
    }

    let outcome = options.result.judge(&findings, gaps.is_empty());

    if options.result.json {
        print_json(&json!({
            "schemaVersion": SCHEMA_VERSION,
            "outcome": outcome.id(),
            "isComplete": gaps.is_empty(),
            "name": vulnerabilities["name"],
            "version": vulnerabilities["version"],
            "ecosystem": vulnerabilities["ecosystem"].as_str().unwrap_or("npm"),
            "malware": malware,
            "otherMalware": others,
            "vulnerabilities": vulnerabilities,
        }))?;
    } else {
        print(&format_result(
            &vulnerabilities,
            &others,
            &findings,
            &gaps,
            is_wordpress,
        ))?;
    }
    Ok(outcome)
}

/// The project in this directory can name scopes that nobody else may know of. Without an ecosystem,
/// the name can be that of a private package of any of them, which the service would look up as one
/// of npm or Composer.
fn refuse_private(name: &str, ecosystem: Option<Ecosystem>) -> Result<(), String> {
    let scopes = read_private_scopes([Path::new(".")])?;
    let (ecosystems, hint): (&[&str], &str) = match &ecosystem {
        Some(ecosystem) => (&[ecosystem.id()], ""),
        None => (
            &["npm", "composer", "pypi"],
            ". For a public package with such a name, say where it is from with --ecosystem",
        ),
    };
    if ecosystems.iter().any(|it| is_private(name, it, &scopes)) {
        return Err(format!(
            "{name} is in a private scope of this project (.package-scanner.json), so its name was not sent, and nothing was checked{hint}"
        ));
    }
    Ok(())
}

/// Splits `@scope/name@1.0.0`, whose first `@` belongs to the name.
fn split_package(value: &str) -> Result<(&str, Option<&str>), String> {
    let value = value.trim();
    let (name, version) = match value.char_indices().skip(1).find(|(_, c)| *c == '@') {
        Some((index, _)) => (&value[..index], Some(&value[index + 1..])),
        None => (value, None),
    };
    if to_token(name).is_none() || name.contains('=') || version == Some("") {
        return Err(
            "Name a package, such as lodash, lodash@4.17.20 or @babel/core@7.0.0".to_owned(),
        );
    }
    Ok((name, version))
}

/// Whether the registry has the release. No answer counts as a no.
fn is_published(
    client: &Client,
    name: &str,
    release: &str,
    ecosystem: Option<Ecosystem>,
) -> Result<bool, String> {
    let mut query = vec![("name", name), ("version", release)];
    query.extend(ecosystem.map(|it| ("ecosystem", it.id())));
    match client.get("/package/metadata", &query) {
        // For a release that npm does not have, the answer is about the latest one. Composer and
        // PyPI can spell the same version in another way, so only a missing package shows there.
        Ok(metadata) => {
            let is_npm = metadata["ecosystem"].as_str().is_none_or(|it| it == "npm");
            Ok(!is_npm || metadata["version"] == release)
        }
        Err(RequestError::Refused { .. }) => Ok(false),
        Err(error) => Err(error.to_string()),
    }
}

/// What keeps the answers from being a clean result.
fn list_gaps(vulnerabilities: &Value, malware: &Value, others: &Value) -> Vec<String> {
    let mut gaps = Vec::new();
    match vulnerabilities["status"].as_str() {
        Some("ok") => {}
        Some("version-unresolved") => gaps.push(
            "There is no such release, or the version names no exact one. Check the name and the version.".to_owned(),
        ),
        _ => gaps.push(
            "The vulnerabilities could not be looked up. Try again later.".to_owned(),
        ),
    }
    if vulnerabilities["isNameUnconfirmed"] == true {
        gaps.push("Nothing was ever recorded under this name. Check the spelling.".to_owned());
    }
    let is_stale = |answer: &Value| answer["malwareListStaleSince"].is_string();
    if is_stale(malware) || is_stale(others) {
        gaps.push(
            "The list of malware is not up to date, so new malware can be missing. Try again later."
                .to_owned(),
        );
    }
    gaps
}

fn format_result(
    vulnerabilities: &Value,
    others: &Value,
    findings: &[Finding],
    gaps: &[String],
    is_wordpress: bool,
) -> String {
    let mut output = format_findings(findings);
    for gap in gaps {
        output += &format!("{} {gap}\n", paint("Not checked:", Style::Yellow));
    }
    let versions: Vec<_> = list(&others["hits"])
        .iter()
        .filter_map(|hit| hit["version"].as_str())
        .map(to_line)
        .collect();
    if !versions.is_empty() {
        let listed = versions[..versions.len().min(MAX_LISTED_VERSIONS)].join(", ");
        output += &format!(
            "{} {} of this package {} malware: {listed}\n",
            paint("Warning:", Style::Yellow),
            count(versions.len(), "other release", "other releases"),
            if versions.len() == 1 { "is" } else { "are" },
        );
    }
    if is_wordpress {
        output += "Plugins and themes are checked for vulnerabilities only, not for malware.\n";
    }
    output += &format_notices(list(&vulnerabilities["hits"]));
    if findings.is_empty() && gaps.is_empty() {
        output += &format!(
            "{}: {}\n",
            describe_package(vulnerabilities),
            paint(
                if is_wordpress {
                    "no known vulnerabilities"
                } else {
                    "no known malware or vulnerabilities"
                },
                Style::Green
            )
        );
    }
    output
}

#[cfg(test)]
mod tests {
    use super::split_package;

    #[test]
    fn splits_a_name_and_a_version() {
        for (value, expected) in [
            ("lodash", ("lodash", None)),
            ("lodash@4.17.20", ("lodash", Some("4.17.20"))),
            ("@babel/core", ("@babel/core", None)),
            ("@babel/core@7.0.0", ("@babel/core", Some("7.0.0"))),
            ("acme/app@^1.0", ("acme/app", Some("^1.0"))),
        ] {
            assert_eq!(split_package(value), Ok(expected));
        }
        for refused in ["", "lodash@", "a b", "requests==2.31.0"] {
            assert!(split_package(refused).is_err(), "{refused}");
        }
    }
}
