# Security Policy

## Supported scope

This repository holds `pkscan`, the command line tool of PackageScanner, and the `package-scanner-cli` skill for coding agents.

Security fixes are applied to the latest version on the default branch. Older snapshots or private forks are not guaranteed to receive backports.

## What this repository does

- Provides a skill definition for agent-driven PackageScanner usage
- Provides a small Node.js helper script that sends explicit requests to the public PackageScanner HTTP API
- Provides `pkscan`, a command line tool in Rust, that sends the files of a project to the same API
- Documents lockfile scans with `curl`, and portable fallback patterns using `curl` or inline Node.js

## Data handling expectations

- Full scans may upload a selected lockfile of npm, a `composer.lock`, a file of Python (`uv.lock`, `poetry.lock` or `requirements.txt`), the lists of WordPress plugins and themes, or several of them, and optionally `package.json`, a Dockerfile, `.nvmrc` or `.node-version`, `.php-version`, `.python-version`, `wp-includes/version.php`, and a list of accepted vulnerabilities with its reasons to `https://www.package-scanner.dev/api`
- The command line tool finds the files it sends by fixed names, which `README.md` lists, and `--dry-run` shows them without sending. Anything else, such as a Dockerfile or a list of accepted vulnerabilities, is only sent when it is named. It refuses files with other names, also behind a link, and files that are no text in UTF-8 or marked UTF-16, takes credentials out of addresses as the helper does, asks the service to keep no report, and follows no redirect
- Lockfile scans with `curl` send the selected files, unchanged, to the same service. `curl` does not validate the filename, so the skill tells agents to send only supported lockfiles, the lists of WordPress, `package.json`, a Dockerfile, `.nvmrc` or `.node-version`, `.php-version`, `.python-version`, `wp-includes/version.php`, and the list of accepted vulnerabilities, and to check a Dockerfile for secrets and the lockfiles and `package.json` for credentials in addresses first
- The helper takes user names, passwords and queries out of the addresses in `package.json`, the lockfiles of npm and Composer and the files of Python before it sends them, because a git dependency or a private index can be named with them. It does not look for secrets anywhere else in these files
- The lists of WP-CLI hold the names, versions and states of the plugins and themes of a site. The skill tells agents to save them outside of the folder of the site, where visitors could open them, and never to send `wp-config.php`
- Single-package lookups send only the package name and optionally the version and the ecosystem
- The install size check (`install-size`, `analyze --install-size`) sends no further files. PackageScanner then asks the public npm registry for the size of each scanned package, which sends the names and versions of all packages, private ones included, to the registry
- The helper must not read or transmit `.npmrc`, `auth.json`, `wp-config.php`, tokens, environment files, or private registry credentials unless a contributor intentionally changes the code to do so
- The helper now validates analyze inputs and only accepts `package.json` plus supported lockfile basenames, `wp-plugins.json` and `wp-themes.json`; it rejects sensitive filenames such as `.npmrc`, `auth.json`, `.env*`, and `credentials.json`
- The helper follows symbolic links before it reads a file, and refuses a link that leads to a file with another name, so a link named `package.json` cannot send an `.npmrc`
- `--base-url` must use HTTPS; plain HTTP is accepted only for `localhost`, `127.0.0.1`, and `[::1]`, and a URL with credentials is refused. The skill tells agents to use it only when the user asks for another server themselves
- The helper reads only regular files of at most 12 MB, and checks the size on the file it has open
- An answer larger than 64 MB is ended, and the text of a failed answer is printed without control characters and shortened to 2000 characters. `--timeout` takes at most 3600 seconds

## Security boundaries

This repository does not attempt to:

- prove a package is compromised with certainty
- keep uploaded project metadata private from the PackageScanner service
- scan arbitrary files outside the paths explicitly supplied by the caller

## Reporting a vulnerability

Please do not open a public issue for undisclosed security vulnerabilities.

### GitHub-hosted repositories

Use **Security → Advisories → Report a vulnerability** on this repository so the report stays private until coordinated disclosure.

Include:

- affected file or document
- reproduction steps
- expected impact
- proof of concept if available

Repository maintainers should enable [private vulnerability reporting](https://docs.github.com/en/code-security/security-advisories/guidance-on-reporting-and-writing-information-about-vulnerabilities/privately-reporting-a-security-vulnerability) on GitHub before promoting this repository broadly.

### If you cannot use GitHub advisories

Contact the repository owners through the security contact or process listed on the hosting platform (for example organization or repository **Security policy**). If none is published yet, add one before wide public distribution.

## Secure contribution rules

- Keep runtime dependencies of the helper at zero, and those of the command line tool few, unless there is a strong justification
- Prefer Node.js standard library APIs
- Add timeouts to all outbound network calls
- Do not expand file collection beyond explicitly provided paths
- Do not add support for sending auth material, registry credentials, or environment files
- Keep documentation aligned with actual data flows
