# PackageScanner CLI Examples

For endpoint details and portable `curl` / Node snippets, see [reference.md](reference.md).

## Trigger phrases

- "Check this `pnpm-lock.yaml` for security issues"
- "Scan this Laravel project, npm and Composer"
- "Does our `composer.lock` have vulnerable packages?"
- "Are the packages in this `uv.lock` safe?"
- "Check our `requirements.txt` for malware"
- "Are there any risky dependencies in `package.json`?"
- "Is `event-stream@3.3.6` flagged as malware?"
- "Look up this npm, Packagist or PyPI package for vulnerabilities or suspicious release timing"
- "Check supply-chain risk with the CLI"
- "Is the Node.js version of this project still safe?"
- "Does our PHP version still get security fixes?"
- "Does this project use a Python version without security fixes?"
- "Does the pnpm version in this project have known vulnerabilities?"
- "Do the plugins of our WordPress site have known vulnerabilities?"
- "Is our WordPress version still safe?"
- "Scan again, but leave out the vulnerabilities we accepted"
- "Which dependencies make `node_modules` so heavy?"

## Example agent behavior

### Lockfile scan

User request:

```text
Check this pnpm-lock.yaml for security issues.
```

Expected behavior:

1. Confirm it is acceptable to upload the lockfile, and `package.json` if it is sent too, to the public PackageScanner service.
2. Send the lockfile with `curl -F` to `/ci/analyze/raw?manager=pnpm`, with `package.json` when it may be uploaded. Do not read the lockfile into the conversation.
3. Report the number of scanned packages (`summary.total`), malware count, vulnerability count, and `analysisId`.
4. If the result has `runtime`, report whether the declared Node.js version needs an update. Without `runtime`, the Node.js version was not checked. Do the same with `packageManagers` for the package manager itself, which was not checked either when the list is missing or empty.
5. If the request failed, or `summary.vulnerabilityUncheckedCount`, `summary.runtimeUncheckedCount` or `summary.packageManagerUncheckedCount` is above `0`, do not report the project as clean. A package manager that is only `not-covered` is an exception: say that it could not be checked.

### Project with npm and Composer

User request:

```text
Check the dependencies of this Laravel project.
```

Expected behavior:

1. Confirm it is acceptable to upload the lockfiles, `package.json`, and `.php-version` to the public PackageScanner service. Never send `auth.json`.
2. Send them with `curl -F` in one request to `/ci/analyze/raw`, with `composer.lock` as `composer-lock` and the `manager` of the npm lockfile.
3. Report the findings of both together, and name the ecosystem of each package. Entries of Composer have `ecosystem: "composer"`.
4. Report the PHP version from the `runtime` entries with `name: "php"`. If the only one has `source: "composer-lock"`, say that the version that runs was not checked.
5. Fix Composer packages with `composer update vendor/name`, and scan again.

### Python project

User request:

```text
Check the Python dependencies of this project.
```

Expected behavior:

1. Take `uv.lock` or `poetry.lock` if there is one, and `requirements.txt` otherwise. Check a `requirements.txt` for credentials in addresses, and do not print any.
2. Confirm it is acceptable to upload the file and `.python-version` to the public PackageScanner service.
3. Send them with `curl -F` in one request to `/ci/analyze/raw`, as `python-lock` and `python-version-file`, with `manager` set to `uv`, `poetry` or `pip`. When the app has an npm lockfile too, send both in one request with the `manager` of npm.
4. Report the findings, and the Python version from the `runtime` entries with `name: "python"`. If the only one has `source: "python-lock"`, say that the version that runs was not checked.
5. If the result has `isPartialRequirements`, say that indirect dependencies were not checked, and suggest a lockfile or the output of `uv export` or pip-compile.
6. Update with `uv lock --upgrade-package <name>==<targetVersion>` or `poetry update --lock <name>`, and scan again before installing.

### Accepted vulnerabilities

User request:

```text
Scan this project. We accepted some vulnerabilities in .github/accepted-vulnerabilities.json.
```

Expected behavior:

1. Confirm it is acceptable to upload the lockfile, `package.json`, and the list with its reasons to the public PackageScanner service.
2. Send them with `curl -F` in one request to `/ci/analyze/raw`, with the list as `accepted-vulnerabilities`.
3. Report the open findings first. Then name the accepted ones with their end dates.
4. If `unusedAcceptances` has entries, report which have expired and which match nothing.
5. Do not add entries or move dates. If a finding has no fix, propose the ID, a reason and an end date, and let the user decide.

### Scan with the metadata check

User request:

```text
Scan this lockfile and package.json, and look for suspicious release timing.
```

Expected behavior:

1. Confirm it is acceptable to upload the selected files to the public PackageScanner service.
2. Prefer the Node.js helper CLI when it exists in the current workspace.
3. Run `analyze --metadata-check` with the lockfile and `package.json`. `/ci/analyze/raw` does not run the metadata check.
4. Report malware count, vulnerability count, metadata alerts, the Node.js version if the result has `runtime`, and the package manager if `packageManagers` has entries.
5. If `summary.vulnerabilityUncheckedCount`, `summary.runtimeUncheckedCount` or `summary.packageManagerUncheckedCount` is above `0`, report the scan as incomplete rather than clean, with the same exception.

### WordPress site

User request:

```text
Check the plugins of this WordPress site.
```

Expected behavior:

1. If the site has a `composer.lock` with its plugins, scan that. Otherwise make the lists with `wp plugin list --format=json` and `wp theme list --format=json`, and save them outside of the folder of the site.
2. Confirm it is acceptable to upload the lists and `wp-includes/version.php` to the public PackageScanner service. Never send `wp-config.php`.
3. Send them with `curl -F` in one request to `/ci/analyze/raw?manager=wordpress-plugins`.
4. Report the vulnerable plugins and themes with the `targetVersion` of each, and the version of WordPress itself from the `runtime` entry with `name: "wordpress"`.
5. Say that plugins and themes were not checked for malware, and name those that are not on WordPress.org, because nothing may be known of them.
6. Propose the updates, with a backup first. Do not change a live site unless the user asks for it.

### Single package reputation check

User request:

```text
Is ua-parser-js suspicious?
```

Expected behavior:

1. Run `search --name ua-parser-js`.
2. If the user wants more context, run `metadata` and `vulnerabilities`.
3. Explain the result in plain language.

### Install size

User request:

```text
Which dependency would free the most space if I removed it?
```

Expected behavior:

1. Confirm it is acceptable to upload the lockfile and `package.json` to the public PackageScanner service.
2. Send both with `curl -F` to `/ci/analyze/raw`, and keep the `analysisId`. Without `package.json`, the direct dependencies of a `yarn.lock` are guessed.
3. Request `/report/<analysisId>/install-size`.
4. List the dependencies with the most `freedBytes`. Leave out those with `neededByOthers: true`, since removing one alone frees nothing.
5. Say that the sizes are unpacked sizes on disk, not the size of a browser bundle.
6. If `unansweredCount` is above `0`, say that the total is too low. If `directDependenciesGuessed` is `true`, call the savings an estimate.

### Re-open a report

User request:

```text
Summarize analysis an_abc123 again.
```

Expected behavior:

1. Run `report --analysis-id an_abc123`.
2. Summarize the risky packages first.

## Preferred summary shape

```markdown
Scan target: pnpm-lock.yaml + package.json
Verdict: malicious

Key findings:

- Malware: 1 hit in example-package@1.2.3
- Vulnerabilities: 2 hits affecting lodash@4.17.20
- Metadata: 1 fresh-release alert on suspicious-package@0.0.1

Next action:

- Malware first: do not install from this lockfile. Remove example-package, or replace it with the release that `replace-version` names
- If example-package@1.2.3 was ever installed, replace the tokens which that machine or CI job could reach
- Then update lodash to the `targetVersion` of its action, after checking that release
```

When some packages could not be checked:

```markdown
Scan target: pnpm-lock.yaml + package.json
Verdict: incomplete, vulnerabilities not checked for 3 of 12 packages

Key findings:

- Malware: no hits
- Vulnerabilities: no hits in the 9 packages that were checked

Next action:

- Run the scan again later, because the vulnerability database did not respond
```
