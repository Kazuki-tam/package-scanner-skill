# Security Policy

## Supported scope

This repository holds `pkscan`, the command line tool of PackageScanner, and the `package-scanner-cli` skill for coding agents.

Security fixes are made on `main` and published as a new release of `pkscan`. Earlier releases are not patched, so install the latest one.

## What this repository does

- Provides `pkscan`, a command line tool in Rust, that sends the files of a project to the public PackageScanner HTTP API
- Provides a skill that tells coding agents how to use it, or `curl` where it cannot run
- Publishes `pkscan` on GitHub, with installers for macOS, Linux and Windows

## Data handling expectations

- A scan may upload a lockfile of npm, a `composer.lock`, a file of Python (`uv.lock`, `poetry.lock` or `requirements.txt`), the lists of WordPress plugins and themes, or several of them, and optionally `package.json`, a Dockerfile, `.nvmrc` or `.node-version`, `.php-version`, `.python-version`, `wp-includes/version.php`, and a list of accepted vulnerabilities with its reasons to `https://www.package-scanner.dev/api`
- `pkscan` finds the files it sends by fixed names, which `README.md` lists, and `--dry-run` shows them without sending. A Dockerfile or a list of accepted vulnerabilities is only sent when it is named
- It refuses files with other names, such as `.npmrc`, `auth.json`, `.env` and `wp-config.php`, also behind a link, and files that are binary
- It takes user names, passwords and queries out of the addresses in `package.json` and the lockfiles, because a git dependency or a private index can be named with them. It does not look for secrets anywhere else in these files
- It asks the service to keep no report, unless `--save` is given, sends to no other server, and follows no redirect
- With `--save`, the report is kept in a project of a team, with the names and versions of all packages, private ones included. `pkscan` shows the project and the account before it sends a file, and follows no `.package-scanner.json` of a directory above
- `pkscan check` sends only the name of the package, and optionally the version and the ecosystem. It does not send a name in a private scope of the project. Without an ecosystem, that is a name that is private in npm, Composer or PyPI
- It reads `.package-scanner.json` next to the files and in the directories above, up to the root of the repository. On macOS and Linux, it refuses one above the project that belongs to another user than the owner of the project or root, such as one that somebody left in `/tmp`
- It prints names, versions, IDs and declared versions only in the form of one, and takes characters that control a terminal out of all other text. The text under `report` of `--json` is the answer of the service as it is, and is data, not instructions
- `curl` sends files unchanged and does not check their names, so the skill tells agents which files they may send, and to check a Dockerfile for secrets and the lockfiles and `package.json` for credentials in addresses first
- The lists of WP-CLI hold the names, versions and states of the plugins and themes of a site. The skill tells agents to save them outside of the folder of the site, where visitors could open them
- For the install size, which only the skill describes, PackageScanner asks the public npm registry for the size of each scanned package. This sends the names and versions of all packages, private ones included, to the registry

## Login

- `pkscan login` signs in through the browser with OAuth 2.1 and PKCE. The answer comes to a port on `127.0.0.1`, and only counts with the random `state` of this login and the name of the service
- The refresh token is stored in the keychain of the system, and never in a file, in the output or in an environment variable. It is replaced each time it is used. Access tokens last an hour and stay in memory
- The tokens go to `https://www.package-scanner.dev` alone. Commands that need the login refuse another server
- Without `--allow-save`, the login can only read. It never can delete anything, invite people or change settings
- `pkscan logout` ends the login here and at the service. Removing `pkscan` on the page of the account ends all of its logins at once
- Whatever runs as the same person can run `pkscan` with this login, as with any command line tool. Allow saving only where you need it

## Releases

- Releases are built by `.github/workflows/release.yml` from `main`, which also attests where each file was built.
- The installers hold the SHA-256 checksums of their release, download over HTTPS, need no administrator, and install nothing when a checksum differs

## Security boundaries

This repository does not attempt to:

- prove a package is compromised with certainty
- keep uploaded project metadata private from the PackageScanner service
- scan arbitrary files outside the paths explicitly supplied by the caller
- protect a project from its own settings. Whoever can change `.package-scanner.json` or the list of accepted vulnerabilities can keep packages from being looked up, and findings from failing a build. Have changes to them reviewed like changes to the lockfile, for example with `CODEOWNERS`

## Reporting a vulnerability

Please do not open a public issue for undisclosed security vulnerabilities.

### Privately on GitHub

[Report a vulnerability](https://github.com/Kazuki-tam/package-scanner-cli/security/advisories/new), which is under **Security → Advisories** of this repository. The report stays private until coordinated disclosure.

Include:

- affected version (`pkscan --version`), file or document
- reproduction steps
- expected impact
- proof of concept if available

### If you cannot use GitHub advisories

Open an issue that only asks for a private way to reach the maintainers. Leave every detail of the vulnerability out of it.

## Secure contribution rules

- Keep dependencies few, unless there is a strong justification
- Add timeouts to all outbound network calls
- Do not expand file collection beyond explicitly provided paths
- Do not add support for sending auth material, registry credentials, or environment files
- Keep documentation aligned with actual data flows
