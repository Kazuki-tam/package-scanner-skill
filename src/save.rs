//! Saves a scan in a project of a team.

use serde_json::{Value, json};

use crate::Failure;
use crate::account::Session;
use crate::args::ScanOptions;
use crate::files::{Project, parent};
use crate::findings::{count, list};
use crate::output::tell;
use crate::project_file::require_project;
use crate::projects::find_project;
use crate::request::SaveTarget;
use crate::text::to_line;

pub const HOW_TO_GO_ON: &str = "Name the files to scan with --lockfile, or add --allow-incomplete.";

/// What became of it.
pub struct Save {
    project: String,
    /// The scan, or why there is none.
    result: Result<Value, Value>,
    changes: Value,
}

/// Which project the scan goes to.
pub fn find_target(options: &ScanOptions) -> Result<SaveTarget, String> {
    let directory = match options.lockfile.first() {
        Some(lockfile) => parent(lockfile),
        None => &options.directory,
    };
    let project = match &options.project {
        Some(project) => project.clone(),
        None => require_project(directory)?,
    };
    Ok(SaveTarget {
        project,
        is_before_merge: !options.main,
        must_be_complete: options.main && !options.result.allow_incomplete,
    })
}

/// The project of the team keeps no trace of a file that was not scanned. For the main branch, whose
/// state the team relies on, somebody has to decide that this is fine.
pub fn refuse_gaps(target: &SaveTarget, project: &Project) -> Result<(), String> {
    if !target.must_be_complete || project.skipped.is_empty() {
        return Ok(());
    }
    Err(format!(
        "Not everything here can be scanned, and the saved state of the main branch would not say so. {HOW_TO_GO_ON}"
    ))
}

/// Makes sure that the person may save before any file is sent, and shows where it goes as whom.
pub fn prepare_save(session: &Session, target: &SaveTarget) -> Result<(), Failure> {
    let account = session.check_save()?;
    let project = find_project(session, &target.project)?;
    if !project.can_save {
        return Err(Failure::Other(format!(
            "You can only view the team of {}, so you cannot save a scan there",
            project.name
        )));
    }
    tell(&format!(
        "Saving as {account} in the project {}, {}",
        project.name,
        describe_state(target)
    ));
    Ok(())
}

pub fn describe_target(target: &SaveTarget) -> String {
    format!("{}, {}", target.project, describe_state(target))
}

fn describe_state(target: &SaveTarget) -> &'static str {
    if target.is_before_merge {
        "as changes that are not merged yet. Add --main for the main branch"
    } else {
        "as the state of the main branch"
    }
}

/// Takes the report out of an answer.
pub fn read_saved(mut answer: Value, target: &SaveTarget) -> Result<(Value, Save), String> {
    let report = answer["report"].take();
    let result = if answer["scan"].is_object() {
        Ok(answer["scan"].take())
    } else if answer["refusal"].is_object() {
        Err(answer["refusal"].take())
    } else {
        return Err("The service did not say whether the scan was saved".to_owned());
    };
    let save = Save {
        project: target.project.clone(),
        result,
        changes: answer["changes"].take(),
    };
    Ok((report, save))
}

impl Save {
    pub fn is_done(&self) -> bool {
        self.result.is_ok()
    }

    pub fn to_json(&self) -> Value {
        json!({
            "isSaved": self.is_done(),
            "project": self.project,
            "scan": self.result.as_ref().ok(),
            "refusal": self.result.as_ref().err(),
            "changes": self.changes,
        })
    }

    pub fn format(&self) -> String {
        match &self.result {
            Ok(scan) => {
                let url = scan["url"].as_str().map(to_line).unwrap_or_default();
                format!(
                    "{}Saved in {}: {url}\n",
                    describe_changes(&self.changes),
                    self.project
                )
            }
            Err(refusal) => {
                let reason = refusal["message"].as_str().map(to_line).unwrap_or_default();
                format!("The scan was not saved in {}: {reason}\n", self.project)
            }
        }
    }
}

/// Nothing when there is no scan to compare with.
pub fn describe_changes(changes: &Value) -> String {
    if !changes.is_object() {
        return String::new();
    }
    format!(
        "Since the scan before: {} new, {} solved\n",
        count(list(&changes["appeared"]).len(), "finding", "findings"),
        list(&changes["resolved"]).len()
    )
}
