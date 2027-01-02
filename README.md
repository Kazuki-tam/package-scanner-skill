# PackageScanner CLI and Skill

This repository has two ways to use PackageScanner from a shell:

- **[`cli/`](cli/README.md)**: `package-scanner-cli`, a command line tool for people and CI, written in Rust.
  It is not released yet, and can be built from source.
- **[`skills/package-scanner-cli/`](skills/package-scanner-cli/README.md)**: the skill
  `package-scanner-cli` for coding agents, which the rest of this page is about.

This skill helps coding agents use the public PackageScanner service to scan npm,
Composer (PHP) and Python lockfiles, npm manifests and the plugins and themes of
WordPress sites, search packages for malware
history, inspect registry metadata signals, check published vulnerabilities, and
find the npm dependencies that make an install heavy.

## Install with `skills`

You do not need a global install. Run the `skills` CLI from npm with `npx`:

```bash
# List skills in this repository
npx skills add Kazuki-tam/package-scanner-cli --list

# Install the PackageScanner skill
npx skills add Kazuki-tam/package-scanner-cli --skill package-scanner-cli

# Optional: global install
npx skills add Kazuki-tam/package-scanner-cli --skill package-scanner-cli -g
```

## Documentation map

| Document                                                                           | Purpose                                                    |
| ---------------------------------------------------------------------------------- | ---------------------------------------------------------- |
| [cli/README.md](cli/README.md)                                                     | The command line tool: options, exit codes, what it sends  |
| [LICENSE](LICENSE)                                                                 | Terms of use                                               |
| [SECURITY.md](SECURITY.md)                                                         | Vulnerability reporting, data handling, boundaries         |
| [CONTRIBUTING.md](CONTRIBUTING.md)                                                 | How to contribute and what to update when behavior changes |
| [skills/package-scanner-cli/SKILL.md](skills/package-scanner-cli/SKILL.md)         | Agent activation rules and workflows                       |
| [skills/package-scanner-cli/README.md](skills/package-scanner-cli/README.md)       | Skill install, runtime model, publish checklist            |
| [skills/package-scanner-cli/reference.md](skills/package-scanner-cli/reference.md) | HTTP endpoints and portable `curl` / Node snippets         |
| [skills/package-scanner-cli/examples.md](skills/package-scanner-cli/examples.md)   | Trigger phrases and example agent behavior                 |

## Repository layout

```text
LICENSE
package.json
pnpm-lock.yaml
tsconfig.json
cli/
└── … Rust sources of the command line tool
src/
└── … TypeScript sources (compiled to the skill helper)
skills/
└── package-scanner-cli/
    ├── SKILL.md
    ├── README.md
    ├── examples.md
    ├── reference.md
    └── scripts/
        └── package_scanner.js   # entry; other .js chunks may be emitted by tsc
```

## Notes

- The published skill is portable: it sends lockfiles directly with `curl`,
  together with `package.json`, a Dockerfile or a version file when the declared
  versions of Node.js, PHP, Python, WordPress and the package manager should be checked, and with a
  list of [accepted vulnerabilities](skills/package-scanner-cli/reference.md#accepted-vulnerabilities)
  when the project has one. It can use
  raw HTTP calls for the rest when the helper script is not available at a
  repo-relative path.
- TypeScript source lives under `src/`, outside the published skill directory
  root that users copy.
- The distributed helper is built into `skills/package-scanner-cli/scripts/`.
  Run `pnpm build` after changing `src/`; it clears old generated `.js` files
  first.
- PackageScanner itself supports scanning uploaded manifests and lockfiles,
  package search, and report sharing through its web flow and related
  integrations.

## Security

Summary: the helper uses only Node.js stdlib; full scans upload selected files
you pass to the public API. The helper only accepts `package.json` for
`--package-json` and `package-lock.json` / `pnpm-lock.yaml` / `yarn.lock` /
`bun.lock` / `composer.lock` / `uv.lock` / `poetry.lock` / `requirements.txt` for
`--lockfile`, `composer.lock` for `--composer-lock`, the three files of Python for
`--python-lock`, `wp-plugins.json` for `--wordpress-plugins` and `wp-themes.json` for
`--wordpress-themes`, and it rejects `.npmrc`, `auth.json`, `.env*`, and similar
sensitive filenames. It refuses a symbolic link that leads to a file with another
name, and a `--base-url` that is not HTTPS (plain HTTP is accepted only for
localhost). It reads only regular files of at most 12 MB, and
takes credentials out of the addresses in the lockfiles and `package.json`. Scans with `curl` can also send a Dockerfile, `.nvmrc` or
`.node-version`, `.php-version`, `.python-version`, `wp-includes/version.php`, and a list of accepted vulnerabilities, without a
filename check and unchanged. For details and
how to report vulnerabilities, see [SECURITY.md](SECURITY.md).

The install size check sends no further files. The service looks up the size of
each scanned package in the public npm registry, by name and version.

## Local validation

```bash
pnpm install
pnpm build
pnpm verify:artifacts
npx skills add . --skill package-scanner-cli --list
node skills/package-scanner-cli/scripts/package_scanner.js health
```

## License

This project is licensed under the MIT License — see [LICENSE](LICENSE).
