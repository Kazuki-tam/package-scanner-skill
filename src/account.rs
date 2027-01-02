//! The login of a person, which the features for teams need.
//!
//! `pkscan` is a program of its own for the sign-in of the service (OAuth 2.1 with PKCE), which
//! answers to this computer alone. What lasts is the refresh token, in the keychain of the system
//! and nowhere else. An access token is never stored.

mod browser;
mod callback;
mod keychain;
mod lock;
mod page;

use std::path::PathBuf;
use std::thread::sleep;
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::rand;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};

use crate::args::{Connection, LoginOptions, WhoamiOptions};
use crate::files::Project;
use crate::output::{SCHEMA_VERSION, print, print_json, tell, tell_address};
use crate::request::{Client, RequestError, SaveTarget};
use crate::text::to_line;
use crate::{Failure, Outcome};
use callback::Listener;
use keychain::{Keychain, SystemKeychain};

/// Where the service publishes who `pkscan` is, and where it may send an answer: to this computer.
const CLIENT_ID: &str = "https://www.package-scanner.dev/oauth/pkscan.json";
const ACCOUNT_PAGE: &str = "https://www.package-scanner.dev/account";
/// Time to sign in to the service and GitHub on the way.
const TIME_TO_ALLOW: Duration = Duration::from_secs(5 * 60);

/// The service gives an answer again that got lost, but only within 30 seconds. After that, it takes
/// the refresh token for stolen. So a lost answer has to be noticed soon, and asked for once more.
const TIME_TO_RENEW: Duration = Duration::from_secs(10);

/// The service marks a token as used shortly before it can give the answer again. A request in
/// between is refused, as if the login had ended.
const TIME_TO_SETTLE: Duration = Duration::from_millis(if cfg!(test) { 10 } else { 1500 });

const LOGIN_NEEDED: &str = "You are not logged in. Run `pkscan login` first.";

pub fn log_in(options: &LoginOptions, connection: &Connection) -> Result<Outcome, Failure> {
    let client = connection.open_for_teams()?;
    let login = Login::new(&client, &SystemKeychain, lock::find_path()?);
    let account = login.start(options, &show_address, TIME_TO_ALLOW)?;
    print(&format!(
        "Logged in as {}\n",
        describe_account(&account, options.allow_save)
    ))?;
    Ok(Outcome::Passed)
}

pub fn log_out(connection: &Connection) -> Result<Outcome, Failure> {
    let client = connection.open_for_teams()?;
    let was_logged_in = Login::new(&client, &SystemKeychain, lock::find_path()?).end()?;
    print(if was_logged_in {
        "Logged out\n"
    } else {
        "You were not logged in\n"
    })?;
    Ok(Outcome::Passed)
}

pub fn show(options: &WhoamiOptions, connection: &Connection) -> Result<Outcome, Failure> {
    let client = connection.open_for_teams()?;
    let account = Session::open(&client)?.get("/account")?;
    if options.json {
        let mut result = json!({"schemaVersion": SCHEMA_VERSION});
        for name in ["account", "canRead", "canSave"] {
            result[name] = account[name].clone();
        }
        print_json(&result)?;
    } else {
        print(&format!(
            "Logged in as {}\n",
            describe_account(&account, false)
        ))?;
    }
    Ok(Outcome::Passed)
}

/// An access to the teams of the person, for as long as the program runs.
pub struct Session<'a> {
    client: &'a Client,
    access_token: String,
}

impl<'a> Session<'a> {
    pub fn open(client: &'a Client) -> Result<Self, Failure> {
        Login::new(client, &SystemKeychain, lock::find_path()?).resume()
    }

    pub fn get(&self, path: &str) -> Result<Value, Failure> {
        self.client
            .get_as(&format!("/mcp/teams/v1{path}"), &self.access_token)
            .map_err(to_failure)
    }

    /// The name of the person, and nothing when they did not allow pkscan to save.
    pub fn check_save(&self) -> Result<String, Failure> {
        let account = self.get("/account")?;
        if account["canSave"] != true {
            return Err(Failure::LoginNeeded(
                "You did not allow pkscan to save scans. Run `pkscan login --allow-save`."
                    .to_owned(),
            ));
        }
        Ok(read_name(&account))
    }

    pub fn save(&self, project: &Project, target: &SaveTarget) -> Result<Value, RequestError> {
        self.client.save(project, target, &self.access_token)
    }
}

#[cfg(test)]
impl<'a> Session<'a> {
    pub fn for_tests(client: &'a Client) -> Self {
        Self {
            client,
            access_token: "access".to_owned(),
        }
    }
}

/// What the person has to answer with another login, and not with another try.
pub fn to_failure(error: RequestError) -> Failure {
    match &error {
        RequestError::Refused { status: 401, .. } => Failure::LoginNeeded(LOGIN_NEEDED.to_owned()),
        RequestError::Refused { code, .. } if code == "NOT_GRANTED" => {
            Failure::LoginNeeded(error.to_string())
        }
        _ => Failure::Other(error.to_string()),
    }
}

struct Login<'a> {
    client: &'a Client,
    keychain: &'a dyn Keychain,
    lock: PathBuf,
}

struct Tokens {
    access: String,
    refresh: String,
}

impl<'a> Login<'a> {
    fn new(client: &'a Client, keychain: &'a dyn Keychain, lock: PathBuf) -> Self {
        Self {
            client,
            keychain,
            lock,
        }
    }

    /// Asks the person in their browser, and gives what the service says of them.
    fn start(
        &self,
        options: &LoginOptions,
        show_address: &dyn Fn(&str, &LoginOptions),
        time_to_allow: Duration,
    ) -> Result<Value, Failure> {
        // Nobody should allow something that cannot be kept then.
        self.keychain.read()?;
        let listener = Listener::bind(options.port.unwrap_or(0))?;
        let redirect_uri = listener.redirect_uri();
        let verifier = create_secret()?;
        let state = create_secret()?;
        let scope = if options.allow_save {
            "scans:read scans:write offline_access"
        } else {
            "scans:read offline_access"
        };
        let address = self.client.to_address(
            "/auth/oauth2/authorize",
            &[
                ("response_type", "code"),
                ("client_id", CLIENT_ID),
                ("redirect_uri", &redirect_uri),
                ("scope", scope),
                ("state", &state),
                ("code_challenge", &to_challenge(&verifier)),
                ("code_challenge_method", "S256"),
                ("resource", &self.resource()),
            ],
        );
        show_address(&address, options);

        let issuer = self.client.to_address("/auth", &[]);
        let code = listener.wait(&state, &issuer, time_to_allow)?;
        let tokens = self
            .request_tokens(
                &[
                    ("grant_type", "authorization_code"),
                    ("code", &code),
                    ("redirect_uri", &redirect_uri),
                    ("code_verifier", &verifier),
                ],
                None,
            )
            .map_err(|error| error.to_string())?;
        // The login before is not ended at the service. If its token was used already, that would end
        // the new login too, and those on all other computers. Nothing knows its token any more.
        let lock = lock::take(&self.lock)?;
        self.keep(&tokens.refresh)?;
        drop(lock);
        Session {
            client: self.client,
            access_token: tokens.access,
        }
        .get("/account")
    }

    /// A refresh token that was used must not stay behind when the new one cannot be stored: when it
    /// comes again, the service ends the logins on all computers of the person.
    fn keep(&self, refresh_token: &str) -> Result<(), String> {
        self.keychain.write(refresh_token).inspect_err(|_| {
            let _ = self.revoke(refresh_token);
            let _ = self.keychain.delete();
        })
    }

    /// Gets an access token. The service gives a new refresh token each time, and takes the one
    /// before for stolen when it comes again later. So only one program at a time may do this.
    fn resume(&self) -> Result<Session<'a>, Failure> {
        let _lock = lock::take(&self.lock)?;
        let Some(refresh_token) = self.keychain.read().map_err(Failure::LoginNeeded)? else {
            return Err(Failure::LoginNeeded(LOGIN_NEEDED.to_owned()));
        };
        let has_ended =
            || Failure::LoginNeeded("Your login has ended. Run `pkscan login` again.".to_owned());
        let tokens = match self.renew(&refresh_token) {
            Ok(tokens) => tokens,
            Err(RequestError::Refused { code, .. }) if code == "invalid_grant" => {
                self.keychain.delete()?;
                return Err(has_ended());
            }
            // The service forgets pkscan some time after nobody allows it any more.
            Err(RequestError::Refused { code, .. }) if code == "invalid_client" => {
                return Err(has_ended());
            }
            Err(RequestError::TimedOut) => {
                return Err(Failure::Other(
                    "The service took too long to renew your login. Try again later.".to_owned(),
                ));
            }
            Err(error) => return Err(Failure::Other(error.to_string())),
        };
        self.keep(&tokens.refresh)?;
        Ok(Session {
            client: self.client,
            access_token: tokens.access,
        })
    }

    fn renew(&self, refresh_token: &str) -> Result<Tokens, RequestError> {
        let request = || {
            self.request_tokens(
                &[
                    ("grant_type", "refresh_token"),
                    ("refresh_token", refresh_token),
                ],
                Some(TIME_TO_RENEW),
            )
        };
        let request_again = || {
            sleep(TIME_TO_SETTLE);
            request()
        };
        match request() {
            Err(
                RequestError::TimedOut
                | RequestError::Failed(_)
                | RequestError::Refused { status: 500.., .. },
            ) => match request_again() {
                // The first request can still be on its way through the service.
                Err(RequestError::Refused { code, .. }) if code == "invalid_grant" => {
                    request_again()
                }
                result => result,
            },
            result => result,
        }
    }

    /// Ends the login here and at the service, and tells whether there was one.
    fn end(&self) -> Result<bool, String> {
        let _lock = lock::take(&self.lock)?;
        let Some(refresh_token) = self.keychain.read()? else {
            return Ok(false);
        };
        self.keychain.delete()?;
        self.revoke(&refresh_token).map_err(|error| {
            format!(
                "You are logged out on this computer, but the service could not be told: {error}. To end the login there too, remove pkscan on {ACCOUNT_PAGE}"
            )
        })?;
        Ok(true)
    }

    fn revoke(&self, refresh_token: &str) -> Result<(), RequestError> {
        let result = self.client.post_form(
            "/auth/oauth2/revoke",
            &[
                ("client_id", CLIENT_ID),
                ("token", refresh_token),
                ("token_type_hint", "refresh_token"),
            ],
            None,
        );
        match result {
            Ok(_) => Ok(()),
            // It has ended already.
            Err(RequestError::Refused { status: 400, .. }) => Ok(()),
            Err(error) => Err(error),
        }
    }

    fn request_tokens(
        &self,
        fields: &[(&str, &str)],
        time_limit: Option<Duration>,
    ) -> Result<Tokens, RequestError> {
        let resource = self.resource();
        let mut form = vec![("client_id", CLIENT_ID), ("resource", &resource)];
        form.extend_from_slice(fields);
        let answer = self
            .client
            .post_form("/auth/oauth2/token", &form, time_limit)?;
        let read = |name: &str| {
            answer[name]
                .as_str()
                .filter(|token| !token.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| RequestError::Failed("The service gave no login".to_owned()))
        };
        Ok(Tokens {
            access: read("access_token")?,
            refresh: read("refresh_token")?,
        })
    }

    /// What the tokens are for. Nothing else of the service takes them.
    fn resource(&self) -> String {
        self.client.to_address("/mcp/teams", &[])
    }
}

/// 256 random bits, in the characters that an address and a verifier of PKCE may have.
fn create_secret() -> Result<String, String> {
    let mut bytes = [0; 32];
    rand::fill(&mut bytes).map_err(|_| "The system gave no random numbers".to_owned())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn to_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(digest(&SHA256, verifier.as_bytes()))
}

fn show_address(address: &str, options: &LoginOptions) {
    match options.port {
        Some(port) => tell(&format!(
            "Open this address in a browser on a computer that forwards its port {port} to here, for example with `ssh -L {port}:127.0.0.1:{port}`:"
        )),
        None => {
            browser::open(address);
            tell("Allow pkscan in your browser. If it did not open, open this address:");
        }
    }
    tell_address(address);
}

fn describe_account(account: &Value, wanted_to_save: bool) -> String {
    let name = read_name(account);
    let rights = match (account["canRead"] == true, account["canSave"] == true) {
        (true, true) => "pkscan can read the scans of your teams, and save new ones.",
        (true, false) if wanted_to_save => {
            "pkscan can read the scans of your teams. You did not allow it to save any."
        }
        (true, false) => {
            "pkscan can read the scans of your teams. To let it save scans too, run `pkscan login --allow-save`."
        }
        (false, _) => "You did not allow pkscan to read the scans of your teams.",
    };
    format!("{name}. {rights}")
}

fn read_name(account: &Value) -> String {
    to_line(account["account"]["name"].as_str().unwrap_or("(no name)"))
}

#[cfg(test)]
mod tests;
