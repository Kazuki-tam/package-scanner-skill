//! Talks to the PackageScanner service.

use std::time::Duration;

use serde_json::Value;
use ureq::Agent;
use ureq::http::{Response, Uri};
use ureq::tls::{Certificate, PemItem, RootCerts, TlsConfig, parse_pem};

use crate::files::{MAX_REQUEST_BYTES, Project};
use crate::text::to_line;

pub const DEFAULT_BASE_URL: &str = "https://www.package-scanner.dev/api";
/// Far more than an answer about the largest lockfile the service takes.
const MAX_RESPONSE_BYTES: u64 = 64 * 1024 * 1024;

pub struct Client {
    agent: Agent,
    base_url: String,
}

#[derive(Debug)]
pub enum RequestError {
    /// The service refused the request, with the code of its answer.
    Refused {
        code: String,
        message: String,
    },
    Failed(String),
}

impl std::fmt::Display for RequestError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RequestError::Refused { message, .. } | RequestError::Failed(message) => {
                formatter.write_str(message)
            }
        }
    }
}

impl Client {
    pub fn new(base_url: &str, timeout: Duration) -> Result<Self, String> {
        let config = Agent::config_builder()
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            // The files go to the service alone, wherever an answer points.
            .max_redirects(0)
            .user_agent(concat!("package-scanner-cli/", env!("CARGO_PKG_VERSION")))
            .tls_config(TlsConfig::builder().root_certs(read_root_certs()?).build())
            .build();
        Ok(Self {
            agent: config.into(),
            base_url: check_base_url(base_url)?,
        })
    }

    pub fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, RequestError> {
        let mut request = self.agent.get(format!("{}{path}", self.base_url));
        for (name, value) in query {
            request = request.query(name, value);
        }
        read_answer(request.header("Accept", "application/json").call())
    }

    /// Sends the files as a form, which takes no space for escaping, and leaves no report behind.
    pub fn analyze(&self, project: &Project) -> Result<Value, RequestError> {
        let (boundary, body) = to_form(project);
        if body.len() > MAX_REQUEST_BYTES {
            return Err(RequestError::Failed(
                "The files are larger than the limit of 4.5 MB together".to_owned(),
            ));
        }
        let scopes = project.private_scopes.join(",");
        let mut request = self
            .agent
            .post(format!("{}/ci/analyze/raw", self.base_url))
            .query("manager", &project.manager)
            .query("storeReport", "false");
        if !scopes.is_empty() {
            request = request.query("privateScopes", &scopes);
        }
        read_answer(
            request
                .header("Accept", "application/json")
                .header(
                    "Content-Type",
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .send(&body[..]),
        )
    }
}

fn to_form(project: &Project) -> (String, Vec<u8>) {
    let contains = |boundary: &str| {
        project
            .files
            .iter()
            .any(|file| file.content.contains(boundary))
    };
    let boundary = (0u64..)
        .map(|number| format!("package-scanner-form-{number}"))
        .find(|boundary| !contains(boundary))
        .expect("a file of limited size cannot hold every number");

    let mut body = Vec::new();
    for file in &project.files {
        let field = file.kind.field();
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{field}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(file.content.as_bytes());
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (boundary, body)
}

fn read_answer(result: Result<Response<ureq::Body>, ureq::Error>) -> Result<Value, RequestError> {
    let fail = |error: ureq::Error| {
        RequestError::Failed(match error {
            ureq::Error::Timeout(_) => {
                "The request timed out. Try again, or raise --timeout.".to_owned()
            }
            ureq::Error::BodyExceedsLimit(_) => {
                "The answer is larger than the limit of 64 MB".to_owned()
            }
            error => format!("The request failed: {}", to_line(&error.to_string())),
        })
    };
    let mut response = result.map_err(fail)?;
    let status = response.status();
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE_BYTES)
        .read_to_vec()
        .map_err(fail)?;
    let answer = serde_json::from_slice::<Value>(&bytes);

    if !status.is_success() {
        let answer = answer.unwrap_or_default();
        let message = answer["message"]
            .as_str()
            .map(to_line)
            .unwrap_or_else(|| to_line(&String::from_utf8_lossy(&bytes)));
        let hint = if answer["retryable"] == true {
            " (try again later)"
        } else {
            ""
        };
        return Err(RequestError::Refused {
            code: answer["code"].as_str().unwrap_or_default().to_owned(),
            message: format!(
                "The service answered with HTTP {}: {message}{hint}",
                status.as_u16()
            ),
        });
    }
    answer.map_err(|_| RequestError::Failed("The answer was not valid JSON".to_owned()))
}

/// The files of a project are sent to this address, so it must be encrypted. Plain HTTP is left for
/// a server on the same machine.
fn check_base_url(value: &str) -> Result<String, String> {
    let uri: Uri = value
        .parse()
        .map_err(|_| "--base-url must be a valid URL".to_owned())?;
    let authority = uri
        .authority()
        .ok_or_else(|| "--base-url must be a valid URL".to_owned())?;
    if authority.as_str().contains('@') || uri.query().is_some() {
        return Err("--base-url must not include credentials or a query".to_owned());
    }
    let is_loopback = matches!(authority.host(), "localhost" | "127.0.0.1" | "[::1]");
    match uri.scheme_str() {
        Some("https") => {}
        Some("http") if is_loopback => {}
        _ => {
            return Err(
                "--base-url must use HTTPS. Plain HTTP is only accepted for localhost.".to_owned(),
            );
        }
    }
    Ok(value.trim_end_matches('/').to_owned())
}

/// The certificates that come with the program, so that it works in an image that has none.
/// `SSL_CERT_FILE` replaces them, for a network whose proxy has a certificate of its own.
fn read_root_certs() -> Result<RootCerts, String> {
    let Some(path) = std::env::var_os("SSL_CERT_FILE").filter(|path| !path.is_empty()) else {
        return Ok(RootCerts::WebPki);
    };
    let fail = |problem: &str| {
        format!(
            "SSL_CERT_FILE: {problem}: {}",
            std::path::Path::new(&path).display()
        )
    };
    let pem = std::fs::read(&path).map_err(|_| fail("the file could not be read"))?;
    let certificates: Vec<Certificate<'static>> = parse_pem(&pem)
        .filter_map(|item| match item {
            Ok(PemItem::Certificate(certificate)) => Some(certificate),
            _ => None,
        })
        .collect();
    if certificates.is_empty() {
        return Err(fail("the file holds no certificate"));
    }
    Ok(RootCerts::from(certificates))
}

#[cfg(test)]
mod tests {
    use super::check_base_url;

    #[test]
    fn sends_files_only_over_an_encrypted_connection() {
        assert_eq!(
            check_base_url("https://x.example/api/").unwrap(),
            "https://x.example/api"
        );
        assert!(check_base_url("http://localhost:3000/api").is_ok());
        assert!(check_base_url("http://[::1]:3000").is_ok());
        for refused in [
            "http://x.example",
            "http://localhost.x.example",
            "http://localhost@x.example",
            "https://user:secret@x.example",
            "https://x.example?token=a",
            "ftp://x.example",
            "x.example",
            "",
        ] {
            assert!(check_base_url(refused).is_err(), "{refused}");
        }
    }
}
