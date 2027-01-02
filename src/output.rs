//! Writes the result to the standard output, and messages to the standard error.

use std::io::{self, ErrorKind, Write};

use serde_json::Value;

use crate::text::{is_unsafe, to_line};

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
    let mut output = escape(&format!("{value:#}"));
    output.push('\n');
    write(io::stdout(), &output)
}

/// JSON may hold characters as they are that control a terminal. They can only be inside of a text.
fn escape(json: &str) -> String {
    let mut output = String::with_capacity(json.len());
    for c in json.chars() {
        if is_unsafe(c) && c != '\n' {
            for unit in c.encode_utf16(&mut [0; 2]) {
                output += &format!("\\u{unit:04x}");
            }
        } else {
            output.push(c);
        }
    }
    output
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

/// Shows an address that this program made, and that is of no use when it is cut off.
pub fn tell_address(address: &str) {
    let _ = writeln!(io::stderr(), "{address}");
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    #[test]
    fn writes_json_that_cannot_control_a_terminal() {
        let value = json!({"a": "b\n\u{9b}2J\u{202e}\u{7f}\u{e0041}あ"});
        let output = super::escape(&format!("{value:#}"));
        assert_eq!(
            output,
            "{\n  \"a\": \"b\\n\\u009b2J\\u202e\\u007f\\udb40\\udc41あ\"\n}"
        );
        assert_eq!(serde_json::from_str::<Value>(&output).unwrap(), value);
    }
}
