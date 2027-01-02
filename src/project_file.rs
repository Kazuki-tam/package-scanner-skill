//! Reads `.package-scanner.json`, which names the project on PackageScanner and its private scopes.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::files::{is_there, read_text};
use crate::scopes::is_scope;

pub const NAME: &str = ".package-scanner.json";

struct ProjectFile {
    path: PathBuf,
    fields: Map<String, Value>,
}

/// Reads the private scopes in these directories and in every one above, up to the repository.
/// Fails when a file cannot be read, because the names that it holds back would be sent.
pub fn read_private_scopes<'a>(
    directories: impl IntoIterator<Item = &'a Path>,
) -> Result<Vec<String>, String> {
    let mut scopes: Vec<String> = Vec::new();
    for directory in directories {
        for file in read_files(directory)? {
            for scope in file.private_scopes()? {
                if !scopes.contains(&scope) {
                    scopes.push(scope);
                }
            }
        }
    }
    Ok(scopes)
}

/// The project that the file of this directory names. In a monorepo, one above can belong to another
/// app, so it is only mentioned, and not followed.
pub fn require_project(directory: &Path) -> Result<String, String> {
    if let Some(project) = read_own_project(directory)? {
        return Ok(project);
    }
    Err(match read_nearest_project(directory)? {
        Some(project) => format!(
            "No {NAME} in this directory names a project. One above names {project}, which can be another app. If this one belongs to it, name {project} in the command."
        ),
        None => format!(
            "No {NAME} in this directory names a project. Run `pkscan init team-id/project-id` there, or name the project in the command. `pkscan projects` lists yours."
        ),
    })
}

fn read_nearest_project(directory: &Path) -> Result<Option<String>, String> {
    for file in read_files(directory)? {
        if let Some(project) = file.project()? {
            return Ok(Some(project));
        }
    }
    Ok(None)
}

pub fn read_own_project(directory: &Path) -> Result<Option<String>, String> {
    let path = directory.join(NAME);
    if !is_there(&path) {
        return Ok(None);
    }
    ProjectFile::read(path)?.project()
}

/// Writes the project into the file of this directory, and keeps what else is in there. Never
/// replaces another project, whose scans would go elsewhere without a word.
pub fn write_project(directory: &Path, project: &str) -> Result<(), String> {
    let path = directory.join(NAME);
    let mut fields = Map::new();
    if is_there(&path) {
        // A link of a project that comes from somebody else can lead to any file.
        if !fs::symlink_metadata(&path).is_ok_and(|file| file.is_file()) {
            return Err(format!(
                "Refusing to write to {}, which is a link or no file",
                path.display()
            ));
        }
        let file = ProjectFile::read(path.clone())?;
        if let Some(named) = file.project()?
            && named != project
        {
            return Err(file.fail(&format!(
                "the file names the project {named}. Change it there, if that is what you want"
            )));
        }
        fields = file.fields;
    }
    fields.insert("project".to_owned(), project.into());
    fs::write(&path, format!("{:#}\n", Value::Object(fields)))
        .map_err(|error| format!("Could not write {}: {error}", path.display()))
}

/// The files in this directory and in those above, up to the repository. The nearest comes first.
fn read_files(directory: &Path) -> Result<Vec<ProjectFile>, String> {
    let project = fs::canonicalize(directory)
        .map_err(|error| format!("Could not read {}: {error}", directory.display()))?;
    let mut files = Vec::new();
    for directory in project.ancestors() {
        let path = directory.join(NAME);
        if is_there(&path) {
            if directory != project {
                refuse_stranger(&path, &project)?;
            }
            files.push(ProjectFile::read(path)?);
        }
        if directory.join(".git").exists() {
            break;
        }
    }
    Ok(files)
}

impl ProjectFile {
    fn read(path: PathBuf) -> Result<Self, String> {
        let fail = |problem: &str| format!("{}: {problem}", path.display());
        let value = serde_json::from_str(&read_text(&path)?)
            .map_err(|_| fail("the file is not valid JSON"))?;
        let Value::Object(fields) = value else {
            return Err(fail("the file must hold a JSON object"));
        };
        Ok(Self { path, fields })
    }

    fn fail(&self, problem: &str) -> String {
        format!("{}: {problem}", self.path.display())
    }

    fn private_scopes(&self) -> Result<Vec<String>, String> {
        let Some(scopes) = self.fields.get("privateScopes") else {
            return Ok(Vec::new());
        };
        scopes
            .as_array()
            .and_then(|scopes| {
                scopes
                    .iter()
                    .map(|scope| scope.as_str().filter(|it| is_scope(it)).map(str::to_owned))
                    .collect()
            })
            .ok_or_else(|| self.fail("privateScopes must be a list of scopes like \"@acme\""))
    }

    fn project(&self) -> Result<Option<String>, String> {
        let Some(project) = self.fields.get("project") else {
            return Ok(None);
        };
        project
            .as_str()
            .filter(|project| is_project(project))
            .map(|project| Some(project.to_owned()))
            .ok_or_else(|| self.fail("project must look like \"team-id/project-id\""))
    }
}

/// Whether a text is the ID of a team and that of a project. It becomes a part of an address.
pub fn is_project(value: &str) -> bool {
    let is_id = |id: &str| {
        !id.is_empty()
            && id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    };
    value
        .split_once('/')
        .is_some_and(|(team, project)| is_id(team) && is_id(project))
}

/// Without a repository, the way up leads through directories such as /tmp, where anybody can leave
/// a file. Its scopes would keep packages from being checked, and the scan would still pass. So a
/// file above the project has to belong to the owner of the project, or to root.
#[cfg(unix)]
fn refuse_stranger(path: &Path, project: &Path) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;

    let fail = |path: &Path, error| format!("Could not read {}: {error}", path.display());
    // Of the link itself, which is what somebody put there.
    let owner = fs::symlink_metadata(path)
        .map_err(|error| fail(path, error))?
        .uid();
    let project_owner = fs::metadata(project)
        .map_err(|error| fail(project, error))?
        .uid();
    if is_trusted_owner(owner, project_owner) {
        return Ok(());
    }
    Err(format!(
        "Refusing to read {}, which belongs to another user than {}. Delete it, or change its owner.",
        path.display(),
        project.display()
    ))
}

/// Windows has no directory that everybody writes to above the projects of a person.
#[cfg(not(unix))]
fn refuse_stranger(_path: &Path, _project: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(unix)]
fn is_trusted_owner(owner: u32, project_owner: u32) -> bool {
    owner == project_owner || owner == 0
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    #[test]
    fn trusts_a_file_above_the_project_of_its_owner_or_root() {
        use super::is_trusted_owner;

        assert!(is_trusted_owner(1000, 1000));
        assert!(is_trusted_owner(0, 1000));
        assert!(!is_trusted_owner(1001, 1000));
        assert!(!is_trusted_owner(1000, 0));
    }

    #[test]
    fn takes_only_the_ids_of_a_team_and_a_project() {
        assert!(super::is_project("acme/web-2"));
        for refused in [
            "acme",
            "acme/",
            "/web",
            "acme/web/scans",
            "acme/..",
            "a/b?c",
            "A/b",
        ] {
            assert!(!super::is_project(refused), "{refused}");
        }
    }
}
