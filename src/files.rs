//! Finds and reads the files of a project. Nothing else than what is listed here leaves the machine.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::credentials::remove_credentials;
use crate::project_file::read_private_scopes;

/// The service takes 4.5 MB for a whole request.
pub const MAX_REQUEST_BYTES: usize = 4_500_000;
/// The first one that exists is taken, as npm prefers its shrinkwrap.
const NPM_LOCKFILES: [(&str, &str); 6] = [
    ("npm-shrinkwrap.json", "npm"),
    ("package-lock.json", "npm"),
    ("pnpm-lock.yaml", "pnpm"),
    ("pnpm-lock.yml", "pnpm"),
    ("yarn.lock", "yarn"),
    ("bun.lock", "bun"),
];
/// The same. A requirements.txt next to one of them is mostly made from it.
const PYTHON_LOCKFILES: [&str; 2] = ["uv.lock", "poetry.lock"];
const REQUIREMENTS_FILE: &str = "requirements.txt";
/// Lockfiles that the service cannot read, and what to do about each.
const UNREADABLE_LOCKFILES: [(&str, &str); 4] = [
    (
        "bun.lockb",
        "Run `bun install --save-text-lockfile` for a bun.lock, and delete it",
    ),
    ("Pipfile.lock", USE_REQUIREMENTS),
    ("pdm.lock", USE_REQUIREMENTS),
    ("pylock.toml", USE_REQUIREMENTS),
];
const USE_REQUIREMENTS: &str =
    "Export the locked versions to a requirements.txt, and name that with --lockfile";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Lockfile,
    PackageJson,
    ComposerLock,
    PythonLock,
    WordPressPlugins,
    WordPressThemes,
    Dockerfile,
    NodeVersion,
    PhpVersion,
    PythonVersion,
    WordPressVersion,
    AcceptedVulnerabilities,
}

impl Kind {
    /// The name of the field in the request.
    pub fn field(self) -> &'static str {
        match self {
            Kind::Lockfile => "lockfile",
            Kind::PackageJson => "package-json",
            Kind::ComposerLock => "composer-lock",
            Kind::PythonLock => "python-lock",
            Kind::WordPressPlugins => "wordpress-plugins",
            Kind::WordPressThemes => "wordpress-themes",
            Kind::Dockerfile => "dockerfile",
            Kind::NodeVersion => "node-version-file",
            Kind::PhpVersion => "php-version-file",
            Kind::PythonVersion => "python-version-file",
            Kind::WordPressVersion => "wordpress-version-file",
            Kind::AcceptedVulnerabilities => "accepted-vulnerabilities",
        }
    }

    /// The ecosystem that an answer has to name when the file was read. npm is never missing.
    pub fn ecosystem(self) -> Option<&'static str> {
        match self {
            Kind::ComposerLock => Some("composer"),
            Kind::PythonLock => Some("pypi"),
            Kind::WordPressPlugins => Some("wordpress-plugins"),
            Kind::WordPressThemes => Some("wordpress-themes"),
            _ => None,
        }
    }

    fn accepts(self, name: &str) -> bool {
        match self {
            Kind::Lockfile => npm_manager(name).is_some(),
            Kind::PackageJson => name == "package.json",
            Kind::ComposerLock => name == "composer.lock",
            Kind::PythonLock => {
                matches!(name, "uv.lock" | "poetry.lock") || is_requirements_file(name)
            }
            Kind::WordPressPlugins => name == "wp-plugins.json",
            Kind::WordPressThemes => name == "wp-themes.json",
            Kind::Dockerfile => {
                let name = name.to_lowercase();
                name.contains("dockerfile") || name.contains("containerfile")
            }
            Kind::NodeVersion => matches!(name, ".nvmrc" | ".node-version"),
            Kind::PhpVersion => name == ".php-version",
            Kind::PythonVersion => name == ".python-version",
            Kind::WordPressVersion => name == "version.php",
            // Its content is checked instead, because its name is up to the project.
            Kind::AcceptedVulnerabilities => name.ends_with(".json"),
        }
    }

    fn accepted_names(self) -> &'static str {
        match self {
            Kind::Lockfile => {
                "package-lock.json, npm-shrinkwrap.json, pnpm-lock.yaml, yarn.lock, bun.lock, composer.lock, uv.lock, poetry.lock or requirements.txt"
            }
            Kind::PackageJson => "package.json",
            Kind::ComposerLock => "composer.lock",
            Kind::PythonLock => "uv.lock, poetry.lock or requirements.txt",
            Kind::WordPressPlugins => "wp-plugins.json",
            Kind::WordPressThemes => "wp-themes.json",
            Kind::Dockerfile => "Dockerfile, or a name that holds it",
            Kind::AcceptedVulnerabilities => "a name that ends in .json",
            Kind::NodeVersion => ".nvmrc or .node-version",
            Kind::PhpVersion => ".php-version",
            Kind::PythonVersion => ".python-version",
            Kind::WordPressVersion => "version.php",
        }
    }
}

fn is_requirements_file(name: &str) -> bool {
    name.contains("requirements") && (name.ends_with(".txt") || name.ends_with(".lock"))
}

fn npm_manager(name: &str) -> Option<&'static str> {
    NPM_LOCKFILES
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, manager)| *manager)
}

/// Which kind of lockfile a file is, by its name.
fn lockfile_kind(path: &Path) -> Kind {
    let name = file_name(path);
    [Kind::ComposerLock, Kind::PythonLock]
        .into_iter()
        .find(|kind| kind.accepts(&name))
        .unwrap_or(Kind::Lockfile)
}

#[derive(Debug)]
pub struct ProjectFile {
    pub kind: Kind,
    pub path: PathBuf,
    /// As it is sent, without the credentials in its addresses.
    pub content: String,
    /// A requirements.txt that nobody named. It can be about something else than the app.
    pub is_guessed: bool,
}

/// What the command line names.
#[derive(Debug, Default)]
pub struct Selection {
    pub directory: PathBuf,
    /// Scanned in place of what is found in the directory.
    pub lockfiles: Vec<PathBuf>,
    pub package_json: Option<PathBuf>,
    pub wordpress_plugins: Option<PathBuf>,
    pub wordpress_themes: Option<PathBuf>,
    pub dockerfile: Option<PathBuf>,
    pub accepted_vulnerabilities: Option<PathBuf>,
}

#[derive(Debug)]
pub struct Project {
    pub files: Vec<ProjectFile>,
    /// What `manager` of the request says.
    pub manager: String,
    /// Scopes whose names the service passes on to nobody.
    pub private_scopes: Vec<String>,
    pub skipped: Vec<Skipped>,
}

impl Project {
    /// Whether a requirements.txt is there that nobody named.
    pub fn has_guessed(&self) -> bool {
        self.files.iter().any(|file| file.is_guessed)
    }

    /// Takes out the requirements.txt that nobody named, and returns its path. Returns nothing when
    /// there is none, or no other file to scan.
    pub fn drop_guessed(&mut self) -> Option<PathBuf> {
        let path = self.files.iter().find(|file| file.is_guessed)?.path.clone();
        self.files
            .retain(|file| !file.is_guessed && file.kind != Kind::PythonVersion);
        self.manager = find_manager(&self.files)?;
        Some(path)
    }
}

/// A file that was found, but not scanned.
#[derive(Debug)]
pub struct Skipped {
    pub path: PathBuf,
    pub reason: String,
}

pub fn collect(selection: &Selection) -> Result<Project, String> {
    let mut files: Vec<ProjectFile> = Vec::new();
    let mut skipped = Vec::new();

    if selection.lockfiles.is_empty() {
        find_files(&selection.directory, &mut files, &mut skipped)?;
    } else {
        for path in &selection.lockfiles {
            let kind = lockfile_kind(path);
            if files.iter().any(|file| file.kind == kind) {
                return Err(format!(
                    "Two lockfiles are of the same kind ({}). Scan them one after the other.",
                    kind.field()
                ));
            }
            files.push(read_named(path, kind)?);
            for kind in companions(kind) {
                push_if_exists(&mut files, parent(path), *kind)?;
            }
        }
    }

    if let Some(path) = &selection.package_json {
        files.retain(|file| file.kind != Kind::PackageJson);
        files.push(read_named(path, Kind::PackageJson)?);
    }
    for (path, kind) in [
        (&selection.wordpress_plugins, Kind::WordPressPlugins),
        (&selection.wordpress_themes, Kind::WordPressThemes),
        (&selection.dockerfile, Kind::Dockerfile),
        (
            &selection.accepted_vulnerabilities,
            Kind::AcceptedVulnerabilities,
        ),
    ] {
        if let Some(path) = path {
            files.retain(|file| file.kind != kind);
            files.push(read_named(path, kind)?);
        }
    }

    skip_wordpress_lists(&files, &mut skipped);

    let manager =
        find_manager(&files).ok_or_else(|| describe_nothing_found(selection, &skipped))?;
    let size: usize = files.iter().map(|file| file.content.len()).sum();
    if size > MAX_REQUEST_BYTES {
        return Err(format!(
            "The files are larger than the limit of 4.5 MB together: {size} bytes"
        ));
    }
    Ok(Project {
        private_scopes: read_private_scopes(files.iter().map(|file| parent(&file.path)))?,
        manager,
        files,
        skipped,
    })
}

/// Most vulnerabilities of a WordPress site are in its plugins, and only their lists tell them.
fn skip_wordpress_lists(files: &[ProjectFile], skipped: &mut Vec<Skipped>) {
    let has = |kind| files.iter().any(|file| file.kind == kind);
    if !has(Kind::WordPressVersion) {
        return;
    }
    for (kind, folder, name, option) in [
        (
            Kind::WordPressPlugins,
            "plugins",
            "plugin",
            "--wordpress-plugins",
        ),
        (
            Kind::WordPressThemes,
            "themes",
            "theme",
            "--wordpress-themes",
        ),
    ] {
        if !has(kind) {
            skipped.push(Skipped {
                path: Path::new("wp-content").join(folder),
                reason: format!(
                    "This is a WordPress site. Pass the list of its {folder} with {option}. Make it outside of the folder of the site: `wp {name} list --format=json > ~/wp-{folder}.json`"
                ),
            });
        }
    }
}

/// The files that say more about a lockfile, and are read from next to it.
fn companions(kind: Kind) -> &'static [Kind] {
    match kind {
        Kind::Lockfile => &[Kind::PackageJson, Kind::NodeVersion],
        Kind::ComposerLock => &[Kind::PhpVersion],
        Kind::PythonLock => &[Kind::PythonVersion],
        _ => &[],
    }
}

fn find_files(
    directory: &Path,
    files: &mut Vec<ProjectFile>,
    skipped: &mut Vec<Skipped>,
) -> Result<(), String> {
    if !directory.is_dir() {
        return Err(format!(
            "Not a directory: {}. To scan one file, use --lockfile.",
            directory.display()
        ));
    }

    for (name, advice) in UNREADABLE_LOCKFILES {
        let path = join(directory, name);
        if is_there(&path) {
            skipped.push(Skipped {
                path,
                reason: format!("The service cannot read a {name}. {advice}"),
            });
        }
    }

    let npm = find_existing(directory, NPM_LOCKFILES.iter().map(|(name, _)| *name));
    if let Some(path) = npm.first() {
        files.push(read_found(path, Kind::Lockfile)?);
        skip_others(&npm, skipped);
    }
    for kind in companions(Kind::Lockfile) {
        push_if_exists(files, directory, *kind)?;
    }
    if npm.is_empty() {
        skip_manifest(directory, "package.json", skipped)?;
        // The service would miss the lockfile of one that needs none.
        if !skipped
            .iter()
            .any(|it| file_name(&it.path) == "package.json")
        {
            files.retain(|file| file.kind != Kind::PackageJson);
        }
    }

    let composer = join(directory, "composer.lock");
    if is_there(&composer) {
        files.push(read_found(&composer, Kind::ComposerLock)?);
        push_if_exists(files, directory, Kind::PhpVersion)?;
    } else {
        skip_manifest(directory, "composer.json", skipped)?;
    }

    let locks = find_existing(directory, PYTHON_LOCKFILES);
    let requirements = join(directory, REQUIREMENTS_FILE);
    let python = if let Some(path) = locks.first() {
        skip_others(&locks, skipped);
        Some(read_found(path, Kind::PythonLock)?)
    } else if is_there(&requirements) {
        let file = read_file(&requirements, Kind::PythonLock)?;
        // Without a line that says something, one that nobody named is no reason to fail.
        has_requirement(&file.content).then_some(ProjectFile {
            is_guessed: true,
            ..file
        })
    } else {
        None
    };
    if let Some(file) = python {
        files.push(file);
        push_if_exists(files, directory, Kind::PythonVersion)?;
    } else if !is_there(&join(directory, "Pipfile.lock")) {
        for name in ["pyproject.toml", "Pipfile"] {
            skip_manifest(directory, name, skipped)?;
        }
    }

    for kind in [Kind::WordPressPlugins, Kind::WordPressThemes] {
        push_if_exists(files, directory, kind)?;
    }
    push_if_exists(files, directory, Kind::WordPressVersion)
}

/// Without a lockfile, nothing tells which releases get installed.
fn skip_manifest(directory: &Path, name: &str, skipped: &mut Vec<Skipped>) -> Result<(), String> {
    let path = join(directory, name);
    if !is_there(&path) {
        return Ok(());
    }
    // One that cannot be read must not look like one without dependencies.
    let has_dependencies = has_dependencies(name, &read_text(&path)?)
        .map_err(|problem| format!("{}: {problem}", path.display()))?;
    if has_dependencies {
        skipped.push(Skipped {
            path,
            reason: "It names dependencies, but there is no lockfile that tells their releases. Make one with its package manager, or name the other lockfiles with --lockfile to leave this out".to_owned(),
        });
    }
    Ok(())
}

fn find_existing<'a>(directory: &Path, names: impl IntoIterator<Item = &'a str>) -> Vec<PathBuf> {
    names
        .into_iter()
        .map(|name| join(directory, name))
        .filter(|path| is_there(path))
        .collect()
}

/// Two lockfiles of one language. Only one can be in use, and nothing tells which.
fn skip_others(paths: &[PathBuf], skipped: &mut Vec<Skipped>) {
    let Some((first, others)) = paths.split_first() else {
        return;
    };
    skipped.extend(others.iter().map(|path| Skipped {
        path: path.clone(),
        reason: format!(
            "{} is there too. Delete the one that is not in use, or name it with --lockfile",
            file_name(first)
        ),
    }));
}

/// Whether something has this name. A link that leads nowhere counts too, and so does what cannot be
/// looked at, so that reading it fails and nothing is overlooked.
pub fn is_there(path: &Path) -> bool {
    !fs::symlink_metadata(path).is_err_and(|error| {
        matches!(
            error.kind(),
            std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
        )
    })
}

/// Whether a manifest names packages that get installed for the project itself.
fn has_dependencies(name: &str, content: &str) -> Result<bool, &'static str> {
    let sections: &[&str] = match name {
        "package.json" => &["dependencies", "devDependencies", "optionalDependencies"],
        "composer.json" => &["require", "require-dev"],
        _ => return Ok(has_toml_dependencies(content)),
    };
    let manifest: Value =
        serde_json::from_str(content).map_err(|_| "the file is not valid JSON")?;
    Ok(sections
        .iter()
        .filter_map(|section| manifest[*section].as_object())
        .flat_map(|packages| packages.keys())
        // Composer also names PHP and its extensions there, which have no vendor.
        .any(|package| name != "composer.json" || package.contains('/')))
}

/// Looks for the lists of packages in a pyproject.toml or a Pipfile, and for an entry in them. Many
/// projects have a pyproject.toml for the settings of their tools alone.
fn has_toml_dependencies(content: &str) -> bool {
    let has_text = |value: &str| value.contains(['"', '\'']);
    let mut section = "";
    let mut is_in_list = false;
    for line in content.lines() {
        // A name comes before any `#` of its address.
        let line = line.split('#').next().unwrap_or_default().trim();
        if is_in_list {
            if has_text(line) {
                return true;
            }
            is_in_list = !line.contains(']');
        } else if let Some(header) = line.strip_prefix('[') {
            section = header.split(']').next().unwrap_or_default().trim();
        } else if let Some((key, value)) = line.split_once('=') {
            let (key, value) = (key.trim(), value.trim());
            let is_about_packages = match section {
                "project" => key == "dependencies",
                "tool.uv" => key == "dev-dependencies",
                "project.optional-dependencies" | "dependency-groups" => true,
                "packages" | "dev-packages" => true,
                _ => {
                    section.starts_with("tool.poetry.")
                        && section.ends_with("dependencies")
                        && key != "python"
                }
            };
            if is_about_packages {
                if !value.starts_with('[') || has_text(value) {
                    return true;
                }
                is_in_list = !value.contains(']');
            }
        }
    }
    false
}

fn push_if_exists(
    files: &mut Vec<ProjectFile>,
    directory: &Path,
    kind: Kind,
) -> Result<(), String> {
    let names: &[&str] = match kind {
        Kind::PackageJson => &["package.json"],
        Kind::NodeVersion => &[".nvmrc", ".node-version"],
        Kind::PhpVersion => &[".php-version"],
        Kind::PythonVersion => &[".python-version"],
        Kind::WordPressPlugins => &["wp-plugins.json"],
        Kind::WordPressThemes => &["wp-themes.json"],
        Kind::WordPressVersion => &["wp-includes/version.php"],
        _ => &[],
    };
    if let Some(path) = names
        .iter()
        .map(|name| join(directory, name))
        .find(|path| is_there(path))
    {
        let file = read_file(&path, kind)?;
        // The service refuses a request with an empty file.
        if !file.content.trim().is_empty() {
            files.push(file);
        }
    }
    Ok(())
}

fn read_found(path: &Path, kind: Kind) -> Result<ProjectFile, String> {
    refuse_empty(read_file(path, kind)?)
}

/// Reads a file that the command line names.
fn read_named(path: &Path, kind: Kind) -> Result<ProjectFile, String> {
    let file = refuse_empty(read_file(path, kind)?)?;
    if kind == Kind::AcceptedVulnerabilities {
        check_acceptances(&file)?;
    }
    Ok(file)
}

fn refuse_empty(file: ProjectFile) -> Result<ProjectFile, String> {
    if file.content.trim().is_empty() {
        return Err(format!("The file is empty: {}", file.path.display()));
    }
    Ok(file)
}

/// The name is checked again on the file that a link leads to. Otherwise a link named package.json
/// could send any file, such as an .npmrc.
fn read_file(path: &Path, kind: Kind) -> Result<ProjectFile, String> {
    let name = file_name(path);
    if let Some((_, advice)) = UNREADABLE_LOCKFILES
        .iter()
        .find(|(unreadable, _)| *unreadable == name)
    {
        return Err(format!("The service cannot read a {name}. {advice}."));
    }
    if !kind.accepts(&name) {
        return Err(format!(
            "Refusing to send {}. Accepted for {}: {}.",
            path.display(),
            kind.field(),
            kind.accepted_names()
        ));
    }
    let real_path = fs::canonicalize(path).map_err(|error| describe_read_error(path, &error))?;
    let real_name = file_name(&real_path);
    if !kind.accepts(&real_name) {
        return Err(format!(
            "Refusing to send {}, a link to a file with another name: {real_name}",
            path.display()
        ));
    }

    let content = read_text(&real_path)?;
    let content = match kind {
        Kind::Lockfile | Kind::PackageJson | Kind::ComposerLock | Kind::PythonLock => {
            remove_credentials(content)
        }
        _ => content,
    };
    Ok(ProjectFile {
        kind,
        path: path.to_owned(),
        content,
        is_guessed: false,
    })
}

pub fn read_text(path: &Path) -> Result<String, String> {
    let fail = |error: std::io::Error| describe_read_error(path, &error);
    // Asked before it is opened, because opening a pipe waits for somebody to write.
    let metadata = fs::metadata(path).map_err(fail)?;
    if !metadata.is_file() {
        return Err(format!("Not a regular file: {}", path.display()));
    }
    // The size is a hint for the memory alone. What is read decides.
    let size = metadata.len().min(MAX_REQUEST_BYTES as u64) as usize;
    let mut bytes = Vec::with_capacity(size + 1);
    File::open(path)
        .map_err(fail)?
        .take(MAX_REQUEST_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(fail)?;
    if bytes.len() > MAX_REQUEST_BYTES {
        return Err(format!(
            "The file is larger than the limit of 4.5 MB: {}",
            path.display()
        ));
    }
    let text = decode(bytes);
    // Such as UTF-16 without a mark, in which no credentials would be found.
    if text.contains('\0') {
        return Err(format!("Not a text file in UTF-8: {}", path.display()));
    }
    Ok(text)
}

/// PowerShell on Windows can write the output of a command in UTF-16. Its mark tells.
fn decode(bytes: Vec<u8>) -> String {
    let decode_utf16 = |bytes: &[u8], read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes.as_chunks().0.iter().map(|pair| read(*pair)).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes.as_slice() {
        [0xff, 0xfe, rest @ ..] => decode_utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => decode_utf16(rest, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        // Most files are this, and are taken as they are, without a copy.
        _ => String::from_utf8(bytes)
            .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned()),
    }
}

fn describe_read_error(path: &Path, error: &std::io::Error) -> String {
    format!("Could not read {}: {error}", path.display())
}

/// Sends nothing but a list of accepted vulnerabilities under this name.
fn check_acceptances(file: &ProjectFile) -> Result<(), String> {
    const FIELDS: [&str; 4] = ["id", "package", "reason", "expires"];
    let fail = |problem: &str| format!("{}: {problem}", file.path.display());
    let value: Value =
        serde_json::from_str(&file.content).map_err(|_| fail("the file is not valid JSON"))?;
    let entries = value.as_array().ok_or_else(|| {
        fail("the file must hold a list of accepted vulnerabilities, each with id, reason and expires")
    })?;
    let is_known = |entry: &Value| {
        entry
            .as_object()
            .is_some_and(|fields| fields.keys().all(|key| FIELDS.contains(&key.as_str())))
    };
    if !entries.iter().all(is_known) {
        return Err(fail(
            "an entry can only have the fields id, package, reason and expires",
        ));
    }
    Ok(())
}

fn has_requirement(content: &str) -> bool {
    content
        .split(['\n', '\r'])
        .map(str::trim_start)
        .any(|line| !line.is_empty() && !line.starts_with('#'))
}

fn find_manager(files: &[ProjectFile]) -> Option<String> {
    let find = |kind| files.iter().find(|file| file.kind == kind);
    if let Some(file) = find(Kind::Lockfile) {
        return npm_manager(&file_name(&file.path)).map(str::to_owned);
    }
    if find(Kind::ComposerLock).is_some() {
        return Some("composer".to_owned());
    }
    if let Some(file) = find(Kind::PythonLock) {
        let manager = match file_name(&file.path).as_str() {
            "uv.lock" => "uv",
            "poetry.lock" => "poetry",
            _ => "pip",
        };
        return Some(manager.to_owned());
    }
    [Kind::WordPressPlugins, Kind::WordPressThemes]
        .into_iter()
        .find(|kind| find(*kind).is_some())
        .map(|kind| kind.field().to_owned())
}

fn describe_nothing_found(selection: &Selection, skipped: &[Skipped]) -> String {
    if let Some(Skipped { path, reason }) = skipped.first() {
        return format!("Nothing to scan. {}: {reason}.", path.display());
    }
    let directory = if selection.directory == Path::new(".") {
        "this directory".to_owned()
    } else {
        selection.directory.display().to_string()
    };
    format!("No lockfile found in {directory}. Name one with --lockfile, or another directory.")
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Without a `./` in front, which nobody typed.
fn join(directory: &Path, name: &str) -> PathBuf {
    if directory == Path::new(".") {
        PathBuf::from(name)
    } else {
        directory.join(name)
    }
}

pub fn parent(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

#[cfg(test)]
mod tests {
    use super::has_dependencies;

    #[test]
    fn knows_a_manifest_that_names_dependencies() {
        for (name, content, expected) in [
            ("package.json", r#"{"devDependencies":{"vite":"^8"}}"#, true),
            ("package.json", r#"{"dependencies":{}}"#, false),
            ("composer.json", r#"{"require-dev":{"a/b":"1"}}"#, true),
            ("composer.json", r#"{"require":{"php":"^8"}}"#, false),
            ("Pipfile", "[packages]\nrequests = \"*\"", true),
            (
                "Pipfile",
                "[packages]\n\n[requires]\npython_version = \"3.14\"",
                false,
            ),
            ("pyproject.toml", "[project]\ndependencies = [\"a\"]", true),
            (
                "pyproject.toml",
                "[project]\ndependencies = [ ] # \"a\"",
                false,
            ),
            (
                "pyproject.toml",
                "[project]\ndependencies = [\n]\nname = \"a\"",
                false,
            ),
            (
                "pyproject.toml",
                "[project]\ndependencies = [\n  # none yet\n  'a',\n]",
                true,
            ),
            (
                "pyproject.toml",
                "[tool.hatch.envs.default]\ndependencies = [\"a\"]",
                false,
            ),
            (
                "pyproject.toml",
                "[tool.uv]\ndev-dependencies = [\"a\"]",
                true,
            ),
            ("pyproject.toml", "[dependency-groups]\ndev = [\"a\"]", true),
            (
                "pyproject.toml",
                "[tool.poetry.dependencies]\npython = \"^3.14\"\n# a\n[tool.ruff]\nfix = true",
                false,
            ),
            (
                "pyproject.toml",
                "[tool.poetry.group.dev.dependencies]\na = \"1\"",
                true,
            ),
        ] {
            assert_eq!(has_dependencies(name, content), Ok(expected), "{content}");
        }
    }
}
