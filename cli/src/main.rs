//! Checks the dependencies of a project with the PackageScanner service.

mod args;
mod check;
mod credentials;
mod files;
mod findings;
mod request;
mod scan;
mod text;

use std::io::Write;
use std::process::ExitCode;

use clap::Parser;

use args::{Arguments, Command};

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

fn main() -> ExitCode {
    // An error of the command line ends the program with 2 as well.
    let arguments = Arguments::parse();
    let result = match &arguments.command {
        Command::Scan(options) => scan::run(options, &arguments.connection),
        Command::Check(options) => check::run(options, &arguments.connection),
    };
    match result {
        Ok(Outcome::Passed) => ExitCode::SUCCESS,
        Ok(Outcome::Failed) => ExitCode::from(1),
        Ok(Outcome::Incomplete) => ExitCode::from(2),
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::from(2)
        }
    }
}

/// Writes the result. A reader that has seen enough, such as `head`, is no error, and does not
/// change the exit code.
pub fn print(output: &str) -> Result<(), String> {
    match std::io::stdout().write_all(output.as_bytes()) {
        Err(error) if error.kind() != std::io::ErrorKind::BrokenPipe => {
            Err(format!("Could not write the result: {error}"))
        }
        _ => Ok(()),
    }
}

/// The form of the JSON output. Raised when a field changes its meaning or goes away, not when one is
/// added. What is under `report`, `malware`, `otherMalware` and `vulnerabilities` is the answer of the
/// service as it is.
pub const SCHEMA_VERSION: u32 = 1;

pub fn print_json(value: &serde_json::Value) -> Result<(), String> {
    print(&format!("{value:#}\n"))
}
