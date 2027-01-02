//! Writes the result to the standard output, and messages to the standard error.

use std::io::{self, ErrorKind, Write};

use serde_json::Value;

use crate::text::to_line;

/// The form of the JSON output. Raised when a field changes its meaning or goes away, not when one is
/// added. What is under `report`, `malware`, `otherMalware` and `vulnerabilities` is the answer of the
/// service as it is.
pub const SCHEMA_VERSION: u32 = 1;

/// Writes the result for people. Its colors are taken out when the output goes to a file or
/// `NO_COLOR` is set, and turned on in a console of Windows that needs it.
pub fn print(output: &str) -> Result<(), String> {
    write(anstream::stdout(), output)
}

pub fn print_json(value: &Value) -> Result<(), String> {
    write(io::stdout(), &format!("{value:#}\n"))
}

/// A reader that has seen enough, such as `head`, is no error, and does not change the exit code.
fn write(mut stream: impl Write, output: &str) -> Result<(), String> {
    match stream
        .write_all(output.as_bytes())
        .and_then(|()| stream.flush())
    {
        Err(error) if error.kind() != ErrorKind::BrokenPipe => {
            Err(format!("Could not write the result: {error}"))
        }
        _ => Ok(()),
    }
}

/// Shows a message, which can hold names of files and text of the service. When nobody can read it,
/// the exit code still tells how it went.
pub fn tell(message: &str) {
    let _ = writeln!(io::stderr(), "{}", to_line(message));
}
