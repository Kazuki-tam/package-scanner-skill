# PackageScanner CLI Examples

For endpoint details and portable `curl` / Node snippets, see [reference.md](reference.md).

## Trigger phrases

- "Check this `pnpm-lock.yaml` for security issues"
- "Are there any risky dependencies in `package.json`?"
- "Is `event-stream@3.3.6` flagged as malware?"
- "Look up this npm package for vulnerabilities or suspicious release timing"
- "Check supply-chain risk with the CLI"
- "Which dependencies make `node_modules` so heavy?"

## Example agent behavior

### Lockfile scan

User request:

```text
Check this pnpm-lock.yaml for security issues.
```

Expected behavior:

1. Confirm it is acceptable to upload the lockfile to the public PackageScanner service.
2. Send the file with `curl --data-binary` to `/ci/analyze/raw?manager=pnpm`. Do not read the lockfile into the conversation.
3. Report the number of scanned packages (`summary.total`), malware count, vulnerability count, and `analysisId`.
4. If the request failed, or `summary.vulnerabilityUncheckedCount` is above `0`, do not report the lockfile as clean.

### Scan with `package.json` and metadata

User request:

```text
Scan this lockfile and package.json for supply-chain issues.
```

Expected behavior:

1. Confirm it is acceptable to upload the selected files to the public PackageScanner service.
2. Prefer the Node.js helper CLI when it exists in the current workspace.
3. Run `analyze` with the lockfile and `package.json`.
4. Report malware count, vulnerability count, metadata alerts, and `analysisId`.
5. If `summary.vulnerabilityUncheckedCount` is above `0`, report the scan as incomplete rather than clean.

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

1. Confirm it is acceptable to upload the lockfile to the public PackageScanner service.
2. Send the lockfile with `curl --data-binary` to `/ci/analyze/raw`, and keep the `analysisId`. For `yarn.lock`, run `analyze --install-size` with `package.json` instead.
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
Verdict: findings detected

Key findings:

- Malware: 1 hit in example-package@1.2.3
- Vulnerabilities: 2 hits affecting lodash@4.17.20
- Metadata: 1 fresh-release alert on suspicious-package@0.0.1

Next action:

- Remove the flagged package and regenerate the lockfile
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
