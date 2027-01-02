//! Checks the dependencies of a project with the PackageScanner service.

mod account;
mod args;
mod check;
mod credentials;
mod files;
mod findings;
mod output;
mod project_file;
mod projects;
mod report;
mod request;
mod save;
mod scan;
mod scopes;
mod skill;
mod text;

#[cfg(test)]
#[path = "../tests/support/server.rs"]
mod test_server;

use std::process::ExitCode;

use clap::Parser;

use args::{Arguments, Command, SkillCommand};

/// What a command found out. A problem that kept it from doing so is an `Err`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    /// Something was found that `--fail-on` names.
    Failed,
    /// Nothing was found, but not everything could be checked, and somebody has to know.
    Incomplete,
}

impl Outcome {
    pub fn id(self) -> &'static str {
        match self {
            Outcome::Passed => "passed",
            Outcome::Failed => "failed",
            Outcome::Incomplete => "incomplete",
        }
    }
}

/// Why a command could not do its work.
#[derive(Debug)]
pub enum Failure {
    /// The person has to log in. An agent that cannot do that takes another way.
    LoginNeeded(String),
    Other(String),
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Failure::Other(message)
    }
}

fn main() -> ExitCode {
    // An error of the command line ends the program with 2 as well.
    let arguments = Arguments::parse();
    match run(&arguments) {
        Ok(Outcome::Passed) => ExitCode::SUCCESS,
        Ok(Outcome::Failed) => ExitCode::from(1),
        Ok(Outcome::Incomplete) => ExitCode::from(2),
        Err(Failure::Other(message)) => {
            output::tell(&format!("error: {message}"));
            ExitCode::from(2)
        }
        Err(Failure::LoginNeeded(message)) => {
            output::tell(&format!("error: {message}"));
            ExitCode::from(3)
        }
    }
}

fn run(arguments: &Arguments) -> Result<Outcome, Failure> {
    let connection = &arguments.connection;
    Ok(match &arguments.command {
        Command::Scan(options) => scan::run(options, connection)?,
        Command::Check(options) => check::run(options, connection)?,
        Command::Status(options) => projects::show_status(options, connection)?,
        Command::Projects(options) => projects::show_all(options, connection)?,
        Command::Init(options) => projects::init(options, connection)?,
        Command::Login(options) => account::log_in(options, connection)?,
        Command::Logout => account::log_out(connection)?,
        Command::Whoami(options) => account::show(options, connection)?,
        Command::Skill(SkillCommand::Install(options)) => skill::install(options)?,
    })
}
