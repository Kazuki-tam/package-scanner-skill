//! Finds and reads the files of a project. Nothing else than what is listed here leaves the machine.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::credentials::remove_credentials;
use crate::scopes::read_private_scopes;

/// The service takes 4.5 MB for a whole request.
pub const MAX_REQUEST_BYTES: usize = 4_500_000;
/// The first one that exists is taken.
const NPM_LOCKFILES: [(&str, &str); 5] = [
    ("package-lock.json", "npm"),
    ("pnpm-lock.yaml", "pnpm"),
    ("pnpm-lock.yml", "pnpm"),
    ("yarn.lock", "yarn"),
    ("bun.lock", "bun"),
];
/// The same. A requirements.txt next to one of the others is mostly made from it.
const PYTHON_LOCKFILES: [&str; 3] = ["uv.lock", "poetry.lock", "requirements.txt"];
/// Lockfiles that the service cannot read, and what to do about each.
const UNREADABLE_LOCKFILES: [(&str, &str); 5] = [
    (
        "bun.lockb",
        "Run `bun install --save-text-lockfile` for a bun.lock, and delete it",
    ),
    (
        "npm-shrinkwrap.json",
        "Rename it to package-lock.json to scan it",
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
                "package-lock.json, pnpm-lock.yaml, yarn.lock, bun.lock, composer.lock, uv.lock, poetry.lock or requirements.txt"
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
            let directory = parent(path);
            for kind in companions(kind) {
                push_if_exists(&mut files, directory, *kind)?;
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
            files.push(read_named(path, kind)?);
        }
    }

    let manager =
        find_manager(&files).ok_or_else(|| describe_nothing_found(selection, &files, &skipped))?;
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
        let path = directory.join(name);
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
    if npm.is_empty()
        && let Some(manifest) = files.iter().find(|file| file.kind == Kind::PackageJson)
        && has_dependencies(&manifest.content)
    {
        skipped.push(Skipped {
            path: manifest.path.clone(),
            reason: "It names dependencies, but without a lockfile nothing tells which releases get installed. Make one, for example with `npm install --package-lock-only`".to_owned(),
        });
    }

    let composer = directory.join("composer.lock");
    if is_there(&composer) {
        files.push(read_found(&composer, Kind::ComposerLock)?);
        push_if_exists(files, directory, Kind::PhpVersion)?;
    }

    let python = find_existing(directory, PYTHON_LOCKFILES);
    if let Some(path) = python.first() {
        let is_guessed = is_requirements_file(&file_name(path));
        let file = read_file(path, Kind::PythonLock)?;
        // Without a line that says something, one that nobody named is no reason to fail.
        if !is_guessed || has_requirement(&file.content) {
            files.push(ProjectFile {
                is_guessed,
                ..refuse_empty(file)?
            });
            push_if_exists(files, directory, Kind::PythonVersion)?;
        }
        let locks: Vec<_> = python
            .into_iter()
            .filter(|path| !is_requirements_file(&file_name(path)))
            .collect();
        skip_others(&locks, skipped);
    }

    push_if_exists(files, directory, Kind::WordPressVersion)
}

fn find_existing<'a>(directory: &Path, names: impl IntoIterator<Item = &'a str>) -> Vec<PathBuf> {
    names
        .into_iter()
        .map(|name| directory.join(name))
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

/// Whether a package.json names packages that get installed for the project itself.
fn has_dependencies(content: &str) -> bool {
    let manifest: Value = serde_json::from_str(content).unwrap_or_default();
    ["dependencies", "devDependencies", "optionalDependencies"]
        .iter()
        .any(|section| {
            manifest[*section]
                .as_object()
                .is_some_and(|packages| !packages.is_empty())
        })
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
        Kind::WordPressVersion => &["wp-includes/version.php"],
        _ => &[],
    };
    if let Some(path) = names
        .iter()
        .map(|name| directory.join(name))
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
    if real_name != name {
        return Err(format!(
            "Refusing to send {}, a link to a file with another name: {real_name}",
            path.display()
        ));
    }

    let content = read_text(&real_path)?;
    let content = match kind {
        Kind::Lockfile | Kind::PackageJson | Kind::ComposerLock | Kind::PythonLock => {
            remove_credentials(&content)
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
    if !fs::metadata(path).map_err(fail)?.is_file() {
        return Err(format!("Not a regular file: {}", path.display()));
    }
    let mut bytes = Vec::new();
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
    // PowerShell on Windows can write the output of a command in UTF-16. Its mark tells.
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        return Ok(String::from_utf16_lossy(&units));
    }
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
    Ok(String::from_utf8_lossy(bytes).into_owned())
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

fn describe_nothing_found(
    selection: &Selection,
    files: &[ProjectFile],
    skipped: &[Skipped],
) -> String {
    let directory = selection.directory.display();
    let has = |kind| files.iter().any(|file| file.kind == kind);
    if let Some(Skipped { path, reason }) = skipped.first() {
        return format!("Nothing to scan. {}: {reason}.", path.display());
    }
    if has(Kind::PackageJson) {
        return format!(
            "No lockfile found in {directory}. A package.json alone does not tell what gets installed. Make a lockfile, for example with `npm install --package-lock-only`."
        );
    }
    if has(Kind::WordPressVersion) {
        return format!(
            "{directory} looks like a WordPress site. Most vulnerabilities are in plugins, so pass the lists of WP-CLI with --wordpress-plugins and --wordpress-themes. Make them outside of the folder of the site: `wp plugin list --format=json > ~/wp-plugins.json` and `wp theme list --format=json > ~/wp-themes.json`."
        );
    }
    format!("No lockfile found in {directory}. Name one with --lockfile, or another directory.")
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn parent(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}
