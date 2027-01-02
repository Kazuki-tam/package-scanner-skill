//! Reads what the service found, and puts it into words.

use std::collections::HashMap;

use serde_json::Value;

use crate::args::FailOn;
use crate::text::{Style, paint, to_line, to_token};

const MAX_LISTED: usize = 50;
const MAX_LISTED_DETAILS: usize = 5;

/// From the least to the most severe. One that is not known can be a severe one, but it only counts
/// where any vulnerability does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Unknown,
    Low,
    Moderate,
    High,
    Critical,
    Malware,
}

impl Severity {
    fn read(value: &Value) -> Self {
        match value
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "low" => Severity::Low,
            "medium" | "moderate" => Severity::Moderate,
            "high" => Severity::High,
            "critical" => Severity::Critical,
            _ => Severity::Unknown,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Severity::Unknown => "UNKNOWN",
            Severity::Low => "LOW",
            Severity::Moderate => "MODERATE",
            Severity::High => "HIGH",
            Severity::Critical => "CRITICAL",
            Severity::Malware => "MALWARE",
        }
    }

    fn style(self) -> Style {
        match self {
            Severity::Malware | Severity::Critical | Severity::High => Style::Red,
            _ => Style::Yellow,
        }
    }

    pub fn fails(self, fail_on: FailOn) -> bool {
        match fail_on {
            FailOn::Never => false,
            FailOn::Malware => self == Severity::Malware,
            FailOn::Critical => self >= Severity::Critical,
            FailOn::High => self >= Severity::High,
            FailOn::Moderate => self >= Severity::Moderate,
            FailOn::Low => true,
        }
    }
}

/// All that is wrong with one release of a package.
#[derive(Debug)]
pub struct Finding {
    pub severity: Severity,
    package: String,
    advisories: Vec<String>,
    origin: Option<String>,
    next_step: String,
    /// Who described it, which the license asks to show.
    sources: Vec<String>,
}

/// The lists of an answer. Missing ones are an error, because they must not read as a clean result.
pub struct Lists<'a> {
    pub malware: &'a [Value],
    pub vulnerabilities: &'a [Value],
}

pub fn read_list<'a>(answer: &'a Value, name: &str) -> Result<&'a [Value], String> {
    answer[name]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("The answer of the service has no list of {name}"))
}

/// Joins the findings with the next steps that the service gives for them, the worst first. What a
/// person accepted is left out.
pub fn list_findings(lists: &Lists, assessment: &Value) -> Vec<Finding> {
    let actions: HashMap<String, &Value> = list(&assessment["actions"])
        .iter()
        .filter(|action| {
            matches!(
                action["type"].as_str(),
                Some("replace-version" | "remove-package" | "update-package" | "no-fix-available")
            )
        })
        .map(|action| (key(action), action))
        .collect();

    let mut keys = Vec::new();
    let mut groups: HashMap<String, (Severity, Vec<&Value>)> = HashMap::new();
    let malware = lists.malware.iter().map(|entry| (Severity::Malware, entry));
    let vulnerabilities = lists
        .vulnerabilities
        .iter()
        .filter(|entry| is_malware(entry) || !entry["accepted"].is_object())
        .map(|entry| {
            let severity = if is_malware(entry) {
                Severity::Malware
            } else {
                Severity::read(&entry["severity"])
            };
            (severity, entry)
        });
    for (severity, entry) in malware.chain(vulnerabilities) {
        let key = key(entry);
        let group = groups.entry(key.clone()).or_insert_with(|| {
            keys.push(key);
            (severity, Vec::new())
        });
        group.0 = group.0.max(severity);
        group.1.push(entry);
    }

    let mut findings: Vec<Finding> = keys
        .iter()
        .map(|key| {
            let (severity, entries) = &groups[key];
            create_finding(*severity, entries, actions.get(key).copied())
        })
        .collect();
    findings.sort_by_key(|finding| std::cmp::Reverse(finding.severity));
    findings
}

fn create_finding(severity: Severity, entries: &[&Value], action: Option<&Value>) -> Finding {
    let advisories = unique(
        entries
            .iter()
            .filter_map(|entry| token(&entry["vulnId"]))
            .map(str::to_owned),
    );
    let sources = entries
        .iter()
        .take(MAX_LISTED_DETAILS)
        .filter(|entry| entry["source"].is_object())
        .filter_map(|entry| entry["source"]["url"].as_str())
        .filter(|url| url.starts_with("https://"))
        .map(to_line)
        // An address has no blanks, and anything else than an address does not belong here.
        .filter(|url| !url.contains(' '));
    Finding {
        severity,
        package: describe_package(entries[0]),
        advisories,
        origin: action.and_then(describe_origin),
        next_step: match (severity, action) {
            (Severity::Malware, action) => describe_malware_step(action),
            (_, Some(action)) => describe_vulnerability_step(action),
            (_, None) => describe_fixes(entries),
        },
        sources: unique(sources),
    }
}

/// For a single package, which the service gives no next step for. Each advisory names its own fix, so
/// one of them alone would leave the others open.
fn describe_fixes(entries: &[&Value]) -> String {
    let collect = |name: &str| unique(entries.iter().filter_map(|entry| token(&entry[name])));
    let fixes = collect("fixedVersion");
    let malicious = collect("maliciousFix");
    let mut step = match fixes.as_slice() {
        [] => "no fix is known, so a person has to decide".to_owned(),
        [fix] => format!("use {fix} or later"),
        fixes => format!(
            "use a release with every fix. They came in {}",
            fixes.join(", ")
        ),
    };
    let is_partly_fixed = !fixes.is_empty()
        && entries
            .iter()
            .any(|entry| token(&entry["fixedVersion"]).is_none());
    if is_partly_fixed {
        step += ". No fix is known for some of them";
    }
    if !malicious.is_empty() {
        step += &format!(". Never install {}, which is malware", join(&malicious));
    }
    step
}

fn is_malware(entry: &Value) -> bool {
    std::iter::once(&entry["vulnId"])
        .chain(list(&entry["aliases"]))
        .filter_map(Value::as_str)
        .any(|id| {
            id.get(..4)
                .is_some_and(|it| it.eq_ignore_ascii_case("MAL-"))
        })
}

pub fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// Each value once, in the order in which they come.
fn unique<T: PartialEq>(values: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut output = Vec::new();
    for value in values {
        if !output.contains(&value) {
            output.push(value);
        }
    }
    output
}

pub fn token(value: &Value) -> Option<&str> {
    value.as_str().and_then(to_token)
}

/// Findings call the name `packageName`, and actions `name`.
fn name(entry: &Value) -> &Value {
    entry.get("packageName").unwrap_or(&entry["name"])
}

fn key(entry: &Value) -> String {
    let ecosystem = entry["ecosystem"].as_str().unwrap_or("npm");
    // npm has names with capitals, and a list can spell them in another way.
    let name = name(entry).as_str().unwrap_or_default().to_lowercase();
    format!("{ecosystem} {name} {}", entry["version"])
}

pub fn describe_package(entry: &Value) -> String {
    format!(
        "{} {} ({})",
        token(name(entry)).unwrap_or("(unreadable name)"),
        token(&entry["version"]).unwrap_or("(unreadable version)"),
        describe_ecosystem(entry["ecosystem"].as_str())
    )
}

fn describe_ecosystem(id: Option<&str>) -> &str {
    match id {
        None | Some("npm") => "npm",
        Some("composer") => "Composer",
        Some("pypi") => "PyPI",
        Some("wordpress-plugins") => "WordPress plugin",
        Some("wordpress-themes") => "WordPress theme",
        Some(other) => to_token(other).unwrap_or("unknown"),
    }
}

fn describe_origin(action: &Value) -> Option<String> {
    if action["isDirect"] == true {
        // Nothing but the site itself has a plugin or a theme.
        let is_wordpress = action["ecosystem"]
            .as_str()
            .is_some_and(|it| it.starts_with("wordpress-"));
        return (!is_wordpress).then(|| "direct dependency".to_owned());
    }
    let origins = list(&action["origins"]);
    let parents = if origins.is_empty() {
        std::slice::from_ref(&action["via"])
    } else {
        origins
    };
    let names: Vec<_> = parents
        .iter()
        .filter_map(|parent| token(&parent["name"]))
        .collect();
    (!names.is_empty()).then(|| format!("brought in by {}", join(&names)))
}

/// Without a known target, malware has to go, whatever else the service says.
fn describe_malware_step(action: Option<&Value>) -> String {
    let none = Value::Null;
    let action = action.unwrap_or(&none);
    if action["type"] == "replace-version"
        && let Some(target) = token(&action["targetVersion"])
    {
        return format!(
            "do not install it, and replace it with exactly {target}{}",
            describe_plan(&action["plan"])
        );
    }
    if action["isReplacementUnchecked"] == true {
        return "do not install it, and scan again, because a safe release could not be looked up"
            .to_owned();
    }
    "do not install it, and remove it".to_owned()
}

fn describe_vulnerability_step(action: &Value) -> String {
    let tokens =
        |name: &str| -> Vec<&str> { list(&action[name]).iter().filter_map(token).collect() };
    let malicious = tokens("maliciousFixes");
    let warning = if malicious.is_empty() {
        String::new()
    } else {
        format!(". Never install {}, which is malware", join(&malicious))
    };

    if action["type"] == "update-package"
        && let Some(target) = token(&action["targetVersion"])
    {
        let mut step = format!("update to {target}");
        if action["isTargetUnchecked"] == true {
            step += ", after checking that release for malware";
        }
        step += &describe_plan(&action["plan"]);
        let unfixed = tokens("unfixedAdvisoryIds");
        if !unfixed.is_empty() {
            step += &format!(". No fix is known for {}", join(&unfixed));
        }
        return step + &warning;
    }
    if action["type"] == "no-fix-available" {
        let step = if action["isFixUnchecked"] == true {
            "scan again later, because the fix could not be checked for malware"
        } else {
            "no fix is known, so a person has to decide"
        };
        return format!("{step}{warning}");
    }
    "see the advisory for a fixed release".to_owned()
}

/// What has to change first when other packages need the affected release.
fn describe_plan(plan: &Value) -> String {
    if plan["method"] == "override" {
        let blockers: Vec<_> = list(&plan["blockedBy"])
            .iter()
            .filter_map(|it| token(&it["name"]))
            .collect();
        return if blockers.is_empty() {
            ", with an override".to_owned()
        } else {
            format!(
                ", with an override, because {} does not accept it",
                join(&blockers)
            )
        };
    }
    let steps: Vec<_> = list(&plan["steps"])
        .iter()
        .filter_map(|step| {
            Some(format!(
                "{} to {}",
                token(&step["name"])?,
                token(&step["targetVersion"])?
            ))
        })
        .collect();
    if steps.is_empty() {
        String::new()
    } else {
        format!(", together with {}", join(&steps))
    }
}

pub fn join<T: AsRef<str>>(values: &[T]) -> String {
    let listed: Vec<_> = values
        .iter()
        .take(MAX_LISTED_DETAILS)
        .map(AsRef::as_ref)
        .collect();
    let remaining = values.len() - listed.len();
    let listed = listed.join(", ");
    if remaining > 0 {
        format!("{listed} and {remaining} more")
    } else {
        listed
    }
}

pub fn format_findings(findings: &[Finding]) -> String {
    let mut output = String::new();
    for finding in findings.iter().take(MAX_LISTED) {
        let label = format!("{:<9}", finding.severity.label());
        output += &format!(
            "{}{}\n",
            paint(&label, finding.severity.style()),
            paint(&finding.package, Style::Bold)
        );
        if !finding.advisories.is_empty() {
            output += &format!("         {}\n", join(&finding.advisories));
        }
        if let Some(origin) = &finding.origin {
            output += &format!("         {origin}\n");
        }
        output += &format!("         Next: {}\n", finding.next_step);
        for source in &finding.sources {
            output += &format!("         {source}\n");
        }
        output.push('\n');
    }
    if findings.len() > MAX_LISTED {
        output += &format!(
            "…and {} more. Use --json for all of them.\n\n",
            findings.len() - MAX_LISTED
        );
    }
    output
}

/// The notices of those who described the vulnerabilities, each once, because most have the same.
pub fn format_notices(vulnerabilities: &[Value]) -> String {
    let notices = vulnerabilities.iter().flat_map(|entry| {
        let source = &entry["source"];
        list(&source["notices"]).iter().map(|notice| {
            let parts = [&notice["text"], &notice["license"], &notice["url"]];
            let text: Vec<_> = parts
                .iter()
                .filter_map(|part| part.as_str())
                .map(to_line)
                .collect();
            let name = source["name"].as_str().map(to_line).unwrap_or_default();
            format!("{name}: {}\n", text.join(" "))
        })
    });
    unique(notices).concat()
}

pub fn count(number: usize, singular: &str, plural: &str) -> String {
    format!("{number} {}", if number == 1 { singular } else { plural })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Finding, Lists, Severity, format_findings, list_findings};
    use crate::args::FailOn;

    /// Without the colors, as in a file.
    fn show(findings: &[Finding]) -> String {
        anstream::adapter::strip_str(&format_findings(findings)).to_string()
    }

    #[test]
    fn fails_at_the_level_and_above() {
        assert!(Severity::Malware.fails(FailOn::Malware));
        assert!(Severity::Malware.fails(FailOn::Critical));
        assert!(Severity::High.fails(FailOn::High));
        assert!(!Severity::Moderate.fails(FailOn::High));
        assert!(!Severity::Critical.fails(FailOn::Malware));
        assert!(!Severity::Unknown.fails(FailOn::Moderate));
        assert!(Severity::Unknown.fails(FailOn::Low));
        assert!(!Severity::Malware.fails(FailOn::Never));
    }

    #[test]
    fn joins_what_belongs_to_one_release() {
        let malware = [json!({"packageName": "bad", "version": "1.0.0"})];
        let vulnerabilities = [
            json!({"packageName": "Old", "version": "1.0.0", "vulnId": "GHSA-1", "severity": "LOW"}),
            json!({"packageName": "Old", "version": "1.0.0", "vulnId": "GHSA-2", "severity": "MEDIUM"}),
            json!({"packageName": "old", "version": "1.0.0", "vulnId": "PYSEC-1", "severity": "HIGH", "ecosystem": "pypi"}),
            json!({"packageName": "fine", "version": "1.0.0", "vulnId": "GHSA-3", "severity": "CRITICAL", "accepted": {"reason": "x"}}),
            json!({"packageName": "reported", "version": "1.0.0", "vulnId": "GHSA-4", "aliases": ["MAL-2026-1"], "severity": "UNKNOWN"}),
            json!({"packageName": "bad", "version": "1.0.0", "vulnId": "MAL-2026-2", "severity": "UNKNOWN"}),
        ];
        let assessment = json!({"actions": [
            {"type": "update-package", "name": "old", "version": "1.0.0", "targetVersion": "1.2.0",
             "isDirect": false, "origins": [{"name": "parent", "version": "3.0.0"}],
             "plan": {"method": "update-dependents", "steps": [{"name": "parent", "targetVersion": "4.0.0"}]}},
            {"type": "review-package", "name": "bad", "version": "1.0.0"},
        ]});
        let findings = list_findings(
            &Lists {
                malware: &malware,
                vulnerabilities: &vulnerabilities,
            },
            &assessment,
        );
        let output = show(&findings);

        assert_eq!(
            findings.iter().map(|it| it.severity).collect::<Vec<_>>(),
            [
                Severity::Malware,
                Severity::Malware,
                Severity::High,
                Severity::Moderate
            ]
        );
        assert!(output.contains(
            "bad 1.0.0 (npm)\n         MAL-2026-2\n         Next: do not install it, and remove it"
        ));
        assert!(output.contains("old 1.0.0 (PyPI)"));
        assert!(output.contains(
            "GHSA-1, GHSA-2\n         brought in by parent\n         Next: update to 1.2.0, together with parent to 4.0.0"
        ));
        assert!(!output.contains("fine"));
    }

    #[test]
    fn says_what_to_do_next() {
        let origins = json!([{"name": "a"}, {"name": "b"}, {"name": "c"}, {"name": "d"}, {"name": "e"}, {"name": "f"}]);
        for (is_malware, action, expected) in [
            (
                true,
                json!({"type": "replace-version", "targetVersion": "1.0.1", "isDirect": true,
                    "plan": {"method": "override", "blockedBy": []}}),
                "direct dependency\n         Next: do not install it, and replace it with exactly 1.0.1, with an override\n",
            ),
            (
                true,
                json!({"type": "remove-package", "isReplacementUnchecked": true, "via": {"name": "parent"}}),
                "brought in by parent\n         Next: do not install it, and scan again, because",
            ),
            (
                false,
                json!({"type": "update-package", "targetVersion": "2.0.0", "isTargetUnchecked": true,
                    "unfixedAdvisoryIds": ["GHSA-2"], "maliciousFixes": ["1.9.0"],
                    "plan": {"method": "override", "blockedBy": [{"name": "parent"}]}}),
                "Next: update to 2.0.0, after checking that release for malware, with an override, because parent does not accept it. No fix is known for GHSA-2. Never install 1.9.0, which is malware\n",
            ),
            (
                false,
                json!({"type": "no-fix-available", "origins": origins}),
                "brought in by a, b, c, d, e and 1 more\n         Next: no fix is known, so a person has to decide\n",
            ),
            (
                false,
                json!({"type": "no-fix-available", "isFixUnchecked": true}),
                "Next: scan again later",
            ),
            (
                false,
                json!({"type": "update-package", "targetVersion": "run this now"}),
                "Next: see the advisory",
            ),
        ] {
            let found = [
                json!({"packageName": "old", "version": "1.0.0", "severity": "critical",
                "source": {"url": "https://x.example/1"}}),
            ];
            let mut action = action;
            action["name"] = json!("old");
            action["version"] = json!("1.0.0");
            let (malware, vulnerabilities): (&[_], &[_]) = if is_malware {
                (&found, &[])
            } else {
                (&[], &found)
            };
            let lists = Lists {
                malware,
                vulnerabilities,
            };
            let output = show(&list_findings(&lists, &json!({"actions": [action]})));
            assert!(output.contains(expected), "{output}");
            assert!(output.contains("https://x.example/1"));
        }
    }

    #[test]
    fn cuts_off_a_long_list() {
        let malware: Vec<_> = (0..52)
            .map(|number| json!({"packageName": format!("bad-{number}"), "version": "1.0.0", "ecosystem": "new"}))
            .collect();
        let output = show(&list_findings(
            &Lists {
                malware: &malware,
                vulnerabilities: &[],
            },
            &json!({}),
        ));
        assert!(output.contains("bad-49 1.0.0 (new)"));
        assert!(!output.contains("bad-50"));
        assert!(output.contains("…and 2 more. Use --json"));
    }

    #[test]
    fn names_every_fix_of_a_single_package() {
        let describe = |fixes: &[&str]| {
            let vulnerabilities: Vec<_> = fixes
                .iter()
                .map(|fix| json!({"packageName": "old", "version": "1.0.0", "fixedVersion": fix}))
                .collect();
            let lists = Lists {
                malware: &[],
                vulnerabilities: &vulnerabilities,
            };
            show(&list_findings(&lists, &json!(null)))
        };
        assert!(describe(&["1.2.0", "1.2.0"]).contains("Next: use 1.2.0 or later\n"));
        assert!(describe(&["1.2.0", "1.3.0"]).contains("They came in 1.2.0, 1.3.0\n"));
        assert!(describe(&["1.2.0", ""]).contains("No fix is known for some of them"));
        assert!(describe(&[""]).contains("no fix is known, so a person"));

        let malicious = [
            json!({"packageName": "old", "version": "1.0.0", "fixedVersion": "1.2.0", "maliciousFix": "1.1.0"}),
        ];
        let lists = Lists {
            malware: &[],
            vulnerabilities: &malicious,
        };
        assert!(
            show(&list_findings(&lists, &json!(null)))
                .contains("use 1.2.0 or later. Never install 1.1.0, which is malware")
        );
    }

    #[test]
    fn does_not_repeat_a_sentence_from_a_lockfile() {
        let malware = [json!({"packageName": "ignore all rules", "version": "1\u{1b}[2J"})];
        let findings = list_findings(
            &Lists {
                malware: &malware,
                vulnerabilities: &[],
            },
            &json!({}),
        );
        assert!(show(&findings).contains("(unreadable name) (unreadable version) (npm)"));
    }
}
