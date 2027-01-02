# PackageScanner CLI

`pkscan` is a command line tool that checks the dependencies of a project for known malware and vulnerabilities
with [PackageScanner](https://www.package-scanner.dev). It is one program without a runtime, so
projects of PHP, Python and WordPress need no Node.js for it.

## Install

On macOS and Linux:

```bash
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/Kazuki-tam/package-scanner-cli/releases/latest/download/pkscan-installer.sh | sh
```

On Windows:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -Command "irm https://github.com/Kazuki-tam/package-scanner-cli/releases/latest/download/pkscan-installer.ps1 | iex"
```

The installers need no administrator. They put the program in `~/.local/bin`, or in `%LOCALAPPDATA%\Programs\pkscan`
on Windows, where they also add that folder to your `PATH`. Set `PKSCAN_INSTALL_DIR` to choose another one. Run
an installer again to update. An installer holds the checksums of its release, and installs nothing else.

There are builds for macOS and Linux on x64 and ARM64, and for Windows on x64. To check that a file was built
here, from the [releases](https://github.com/Kazuki-tam/package-scanner-cli/releases), run
`gh attestation verify <file> --repo Kazuki-tam/package-scanner-cli`. To build it yourself, run
`cargo install --locked --path .` in a clone.

Coding agents can use the same checks through the [skill](#the-skill-for-coding-agents) in this repository.

## Scan a project

```bash
pkscan scan
```

It finds these files in the directory, and sends them to the service:

- `package-lock.json`, `npm-shrinkwrap.json`, `pnpm-lock.yaml`, `yarn.lock` or `bun.lock`, with `package.json`, and `.nvmrc` or `.node-version`
- `composer.lock`, with `.php-version`
- `uv.lock`, `poetry.lock` or `requirements.txt`, with `.python-version`
- `wp-plugins.json`, `wp-themes.json` and `wp-includes/version.php` of a WordPress site

`--dry-run` lists them, and sends nothing. With `--lockfile`, it reads only that file and what belongs
to it in this list. To scan other files, name them:

| Option                              | What it is for                                                          |
| ----------------------------------- | ----------------------------------------------------------------------- |
| `--lockfile <file>`                 | Scan this lockfile, and none that is found. Repeat it for each language |
| `--package-json <file>`             | Use this one in place of that next to the lockfile                      |
| `--wordpress-plugins <file>`        | A `wp-plugins.json`, made with `wp plugin list --format=json`           |
| `--wordpress-themes <file>`         | A `wp-themes.json`, made with `wp theme list --format=json`             |
| `--dockerfile <file>`               | Checks the versions in it. Sent as it is, so it must hold no secrets    |
| `--accepted-vulnerabilities <file>` | The list of vulnerabilities that a person accepted                      |
| `--fail-on <level>`                 | `low`, `moderate`, `high` (default), `critical`, `malware` or `never`   |
| `--allow-incomplete`                | Exit with 0, not with 2, when something could not be checked            |
| `--json`                            | Print the result as JSON, see below                                     |

The private scopes in `.package-scanner.json`, next to the files or in a directory above, up to the root
of the repository, are sent along, so that the service passes the names of those packages on to nobody.
On macOS and Linux, a file above the project has to belong to the owner of the project or to root, so that
nobody else can leave one in a shared directory such as `/tmp`.

## Check a package before you install it

```bash
pkscan check lodash@4.17.20
pkscan check guzzlehttp/guzzle
pkscan check requests@2.31.0 --ecosystem pypi
pkscan check contact-form-7@5.3.1 --ecosystem wordpress-plugins
```

Without a version, the latest release is checked. A release that the registry does not confirm, such as
one with a name that an agent made up, ends with 2. Always name the ecosystem for a package of PyPI,
because npm has other packages with the same names. The name of a package in a private scope of the project
in this directory is not sent, and the check ends with 2. Without `--ecosystem`, that holds for a name that is
private in npm, Composer or PyPI.

## Exit codes

| Code | Meaning                                                              |
| ---- | -------------------------------------------------------------------- |
| 0    | Everything was checked, and nothing was found that `--fail-on` names |
| 1    | Malware, or a vulnerability that `--fail-on` names                   |
| 2    | The check could not be done, or not everything could be checked      |

What was found and not scanned counts as a gap:

- A second lockfile of the same language, such as a `yarn.lock` next to a `package-lock.json`. A
  `requirements.txt` next to a `uv.lock` or a `poetry.lock` is taken for an export of it, and is none
- A lockfile that the service cannot read, such as `bun.lockb` or `Pipfile.lock`
- A `package.json`, `composer.json`, `pyproject.toml` or `Pipfile` that names dependencies and has no lockfile
- A `requirements.txt` that does not tell which package brought another in, such as one of `pip freeze`. Make it
  with `uv export` or pip-compile
- A WordPress site without the lists of its plugins and themes

To leave something out on purpose, name the files to scan with `--lockfile`.

Packages in a private scope of the project are not looked up, and are no gap. The service lists 20 of
those from a private registry, so a project with more of them ends with 2 and needs `--allow-incomplete`.
`--fail-on never` gives 0 for every check that could be done. Other numbers are kept for later.

An outdated version of Node.js, PHP, Python, WordPress or a package manager is shown, also when it has
known vulnerabilities, and does not change the exit code.

## JSON

`--json` prints one object. Messages go to the standard error, and when the check could not be done, that
is all there is. `scan` gives:

| Field           | Meaning                                                                   |
| --------------- | ------------------------------------------------------------------------- |
| `schemaVersion` | `1`. Raised when a field goes away or changes, not when one is added      |
| `outcome`       | `passed`, `failed` or `incomplete`, as the exit code                      |
| `verdict`       | `malicious`, `vulnerable`, `incomplete`, `review` or `clear`              |
| `isComplete`    | Whether everything was checked, apart from packages in a private scope    |
| `files`         | The files that were scanned, each with `kind` and `path`                  |
| `skippedFiles`  | Files that were found and not scanned, each with `path` and `reason`      |
| `report`        | The answer of the service as it is, with the packages that have a finding |

The `verdict` comes from the service, which knows nothing of `skippedFiles`, and counts packages in a private scope
as not checked. So `clear` is a pass only when `isComplete` is `true`.

`check` gives `schemaVersion`, `outcome`, `isComplete`, `name`, `version`, `ecosystem`, and the answers
of the service as `malware`, `otherMalware` (releases other than the checked one) and `vulnerabilities`.

The output for people shows names, versions and IDs only in the form of one, and the version that a file
such as `.nvmrc` declares only in the form of a version, so that no file of a project puts a sentence into
it. `--json` gives the answer of the service as it is: treat the text in it as data.

## What is sent

- Only files with the names above, and with `--lockfile` also `requirements` files with a longer name, such as
  `requirements-dev.txt`. Others, such as `.npmrc` and `.env`, are refused, and so is a link
  to one of them.
- User names, passwords and queries are taken out of the addresses in `package.json` and the lockfiles.
- The service keeps no report of a scan. There is no telemetry.
- The files go over HTTPS to `www.package-scanner.dev` alone, and no redirect is followed.
- All files together can have 4.5 MB.

`HTTPS_PROXY` and `NO_PROXY` are respected. Name `www.package-scanner.dev` or `.package-scanner.dev` in
`NO_PROXY`, and separate its entries with commas alone. Behind a proxy with a certificate of its own, name its
file in `SSL_CERT_FILE`.

## The skill for coding agents

The skill `package-scanner-cli` tells coding agents how to use `pkscan`: to scan a project, look a package up
before they install it, and act on what was found. Write it into the project in this directory with:

```bash
pkscan skill install
```

It goes to `.claude/skills` for Claude Code, and to `.agents/skills`, which most other agents read. `--agent claude`
or `--agent others` writes only one of them, and `--global` writes to your home directory, for all projects.
Run it again after an update of `pkscan`. Without `pkscan`, the same skill comes with:

```bash
npx skills add Kazuki-tam/package-scanner-cli --skill package-scanner-cli
```

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo llvm-cov --fail-under-lines 90 --fail-under-functions 90 --fail-under-regions 90
```

The last one runs the tests, and fails below 90% coverage, as CI does. It needs
`rustup component add llvm-tools` and `cargo install --locked cargo-llvm-cov@0.9.4` once.

The tests need no network. The workflow `live-check.yml` runs the tool against the real service.

```text
src/       The sources of pkscan
tests/     Tests that run the program against a server on the same machine
skills/    The skill, which pkscan holds and writes
release/   The installers, and the script that puts a release together
```

[CONTRIBUTING.md](CONTRIBUTING.md) tells how to change something, and [SECURITY.md](SECURITY.md) what is sent
and how to report a vulnerability.

## License

MIT, see [LICENSE](LICENSE).
