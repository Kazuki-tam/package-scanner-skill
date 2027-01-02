use std::path::PathBuf;
use std::time::Duration;

use clap::{Args, Parser, Subcommand, ValueEnum};

use crate::Outcome;
use crate::findings::Finding;
use crate::project_file::is_project;
use crate::request::{Client, DEFAULT_BASE_URL};

/// Check dependencies for known malware and vulnerabilities with PackageScanner
#[derive(Parser)]
#[command(name = "pkscan", version, after_help = EXIT_CODES)]
pub struct Arguments {
    #[command(subcommand)]
    pub command: Command,
    #[command(flatten)]
    pub connection: Connection,
}

const EXIT_CODES: &str = "Exit codes:
  0  Everything was checked, and nothing was found that --fail-on names
  1  Malware, or a vulnerability that --fail-on names
  2  The check could not be done, or not everything could be checked
  3  You have to log in first, with `pkscan login`";

#[derive(Subcommand)]
pub enum Command {
    /// Scan the lockfiles of a project
    Scan(Box<ScanOptions>),
    /// Check one package, before you install it
    Check(CheckOptions),
    /// Show the latest saved scan of a project of your team. Needs a login
    Status(StatusOptions),
    /// List the projects of your teams. Needs a login
    Projects(ProjectsOptions),
    /// Name the project of your team in .package-scanner.json, for `scan --save` and `status`
    Init(InitOptions),
    /// Log in to PackageScanner with your browser, to use the projects of your teams
    Login(LoginOptions),
    /// End the login on this computer
    Logout,
    /// Show who is logged in, and what you allow pkscan
    Whoami(WhoamiOptions),
    /// Manage the skill that tells coding agents how to use this program
    #[command(subcommand)]
    Skill(SkillCommand),
}

#[derive(Subcommand)]
pub enum SkillCommand {
    /// Write the skill to where coding agents look for it, or update it there
    Install(SkillOptions),
}

#[derive(Args)]
pub struct SkillOptions {
    /// For all of your projects, in your home directory, and not for the one in this directory
    #[arg(long, short)]
    pub global: bool,
    /// Only for this agent. Without it, for both
    #[arg(long, value_enum)]
    pub agent: Option<Agent>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Agent {
    /// Claude Code, which reads .claude/skills
    Claude,
    /// Those that read .agents/skills, such as Codex, Cursor and GitHub Copilot
    Others,
}

#[derive(Args)]
pub struct ScanOptions {
    /// The project to scan. Its lockfiles of npm, pnpm, Yarn, Bun, Composer and Python are found
    #[arg(default_value = ".", value_name = "DIRECTORY")]
    pub directory: PathBuf,
    /// Scan this lockfile, and none that is found. Repeat it for one of each language
    #[arg(long, value_name = "FILE", conflicts_with = "directory")]
    pub lockfile: Vec<PathBuf>,
    /// Use this package.json in place of the one next to the lockfile
    #[arg(long, value_name = "FILE")]
    pub package_json: Option<PathBuf>,
    /// Scan a wp-plugins.json too, made with `wp plugin list --format=json`
    #[arg(long, value_name = "FILE")]
    pub wordpress_plugins: Option<PathBuf>,
    /// Scan a wp-themes.json too, made with `wp theme list --format=json`
    #[arg(long, value_name = "FILE")]
    pub wordpress_themes: Option<PathBuf>,
    /// Check the versions in this Dockerfile. It is sent as it is, so it must hold no secrets
    #[arg(long, value_name = "FILE")]
    pub dockerfile: Option<PathBuf>,
    /// The list of vulnerabilities that a person accepted
    #[arg(long, value_name = "FILE")]
    pub accepted_vulnerabilities: Option<PathBuf>,
    /// Save the scan in the project of your team that .package-scanner.json names. Needs a login
    #[arg(long)]
    pub save: bool,
    /// Save it in this project, such as acme/web
    #[arg(long, value_name = "TEAM/PROJECT", requires = "save", value_parser = parse_project)]
    pub project: Option<String>,
    /// Save it as the state of the main branch. Without it, it counts as one of changes that were not merged yet.
    /// Refused when something found here cannot be scanned, unless --allow-incomplete is given
    #[arg(long, requires = "save")]
    pub main: bool,
    /// List the files that would be sent, and send nothing
    #[arg(long, conflicts_with = "json")]
    pub dry_run: bool,
    #[command(flatten)]
    pub result: ResultOptions,
}

#[derive(Args)]
pub struct CheckOptions {
    /// Such as lodash@4.17.20 or guzzlehttp/guzzle. Without a version, the latest one is checked
    #[arg(value_name = "PACKAGE[@VERSION]")]
    pub package: String,
    /// Where the package is from. Without it, vendor/name is of Composer and any other of npm
    #[arg(long, short, value_enum)]
    pub ecosystem: Option<Ecosystem>,
    #[command(flatten)]
    pub result: ResultOptions,
}

#[derive(Args)]
pub struct StatusOptions {
    /// Such as acme/web. Without it, the one that .package-scanner.json names
    #[arg(value_name = "TEAM/PROJECT", value_parser = parse_project)]
    pub project: Option<String>,
    #[command(flatten)]
    pub result: ResultOptions,
}

#[derive(Args)]
pub struct InitOptions {
    /// Such as acme/web. `pkscan projects` lists them
    #[arg(value_name = "TEAM/PROJECT", value_parser = parse_project)]
    pub project: String,
}

#[derive(Args)]
pub struct ProjectsOptions {
    /// Print the projects as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct LoginOptions {
    /// Also allow pkscan to save scans. Without it, it can only read them
    #[arg(long)]
    pub allow_save: bool,
    /// Wait for your browser at this port, and do not open one. For a computer that you use over SSH
    #[arg(long, value_parser = clap::value_parser!(u16).range(1024..))]
    pub port: Option<u16>,
}

#[derive(Args)]
pub struct WhoamiOptions {
    /// Print the account as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct ResultOptions {
    /// The least severe finding that leads to exit code 1
    #[arg(long, value_enum, default_value_t = FailOn::High, value_name = "LEVEL")]
    pub fail_on: FailOn,
    /// Exit with 0, not with 2, when nothing was found but not everything could be checked
    #[arg(long)]
    pub allow_incomplete: bool,
    /// Print the result as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct Connection {
    /// Seconds to wait for the service
    #[arg(long, global = true, default_value_t = 120, value_name = "SECONDS",
        value_parser = clap::value_parser!(u64).range(1..=3600))]
    timeout: u64,
    /// Send the files to another server. Use HTTPS, or HTTP on localhost
    #[arg(long, global = true, default_value = DEFAULT_BASE_URL, value_name = "URL", hide = true)]
    base_url: String,
}

fn parse_project(value: &str) -> Result<String, String> {
    if is_project(value) {
        Ok(value.to_owned())
    } else {
        Err("it must look like team-id/project-id".to_owned())
    }
}

impl ResultOptions {
    pub fn judge(&self, findings: &[Finding], is_complete: bool) -> Outcome {
        if findings
            .iter()
            .any(|finding| finding.severity.fails(self.fail_on))
        {
            Outcome::Failed
        } else if is_complete || self.allow_incomplete || self.fail_on == FailOn::Never {
            Outcome::Passed
        } else {
            Outcome::Incomplete
        }
    }
}

impl Connection {
    pub fn open(&self) -> Result<Client, String> {
        Client::new(&self.base_url, Duration::from_secs(self.timeout))
    }

    /// The login of a person goes to the service alone.
    pub fn open_for_teams(&self) -> Result<Client, String> {
        if self.base_url != DEFAULT_BASE_URL {
            return Err("--base-url does not go with a command that needs a login".to_owned());
        }
        self.open()
    }
}

/// From the strictest to none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum FailOn {
    /// Any vulnerability, also one whose severity is not known, and malware
    Low,
    Moderate,
    High,
    Critical,
    /// Malware alone
    Malware,
    /// Nothing
    Never,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Ecosystem {
    Npm,
    Composer,
    Pypi,
    WordpressPlugins,
    WordpressThemes,
}

impl Ecosystem {
    pub fn id(self) -> &'static str {
        match self {
            Ecosystem::Npm => "npm",
            Ecosystem::Composer => "composer",
            Ecosystem::Pypi => "pypi",
            Ecosystem::WordpressPlugins => "wordpress-plugins",
            Ecosystem::WordpressThemes => "wordpress-themes",
        }
    }

    pub fn is_wordpress(self) -> bool {
        matches!(
            self,
            Ecosystem::WordpressPlugins | Ecosystem::WordpressThemes
        )
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    #[test]
    fn defines_a_valid_command_line() {
        super::Arguments::command().debug_assert();
    }
}
