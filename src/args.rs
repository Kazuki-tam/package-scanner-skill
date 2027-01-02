use std::path::PathBuf;
use std::time::Duration;

use clap::{Args, Parser, Subcommand, ValueEnum};

use crate::Outcome;
use crate::findings::Finding;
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
  2  The check could not be done, or not everything could be checked";

#[derive(Subcommand)]
pub enum Command {
    /// Scan the lockfiles of a project
    Scan(ScanOptions),
    /// Check one package, before you install it
    Check(CheckOptions),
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
