import path from "node:path";

import {
  COMPOSER_LOCKFILE_BASENAME,
  FORBIDDEN_UPLOAD_BASENAMES,
  FORBIDDEN_UPLOAD_PATTERNS,
  LOCKFILE_TO_MANAGER,
  PACKAGE_MANAGERS,
  PYTHON_LOCKFILE_BASENAMES,
  SUPPORTED_PACKAGE_JSON_BASENAME,
  SUPPORTED_LOCKFILE_NAMES,
  WORDPRESS_PLUGINS_BASENAME,
  WORDPRESS_THEMES_BASENAME,
} from "./constants";
import { fail } from "./cli_error";
import { readText, resolveRealPath } from "./read_text";
import type { CommandOptions, JsonObject, ReadTextFn, ResolveRealPathFn } from "./types";

type AnalyzeFileOption =
  | "--lockfile"
  | "--package-json"
  | "--composer-lock"
  | "--python-lock"
  | "--wordpress-plugins"
  | "--wordpress-themes";
type LockfileLanguage = "npm" | "composer" | "python";

const ALLOWED_ANALYZE_BASENAMES: Record<AnalyzeFileOption, ReadonlySet<string>> = {
  "--lockfile": SUPPORTED_LOCKFILE_NAMES,
  "--package-json": new Set([SUPPORTED_PACKAGE_JSON_BASENAME]),
  "--composer-lock": new Set([COMPOSER_LOCKFILE_BASENAME]),
  "--python-lock": new Set(PYTHON_LOCKFILE_BASENAMES),
  "--wordpress-plugins": new Set([WORDPRESS_PLUGINS_BASENAME]),
  "--wordpress-themes": new Set([WORDPRESS_THEMES_BASENAME]),
};

export function inferManager(lockfilePath: string): string | null {
  const fileName = path.basename(lockfilePath);
  return Object.hasOwn(LOCKFILE_TO_MANAGER, fileName) ? LOCKFILE_TO_MANAGER[fileName] : null;
}

function getLanguage(manager: string): LockfileLanguage {
  if (manager === "composer") {
    return "composer";
  }
  return ["uv", "poetry", "pip"].includes(manager) ? "python" : "npm";
}

function isForbiddenUploadBasename(fileName: string): boolean {
  return (
    FORBIDDEN_UPLOAD_BASENAMES.has(fileName) ||
    FORBIDDEN_UPLOAD_PATTERNS.some((pattern) => pattern.test(fileName))
  );
}

function getAllowedAnalyzeBasenames(optionName: AnalyzeFileOption): ReadonlySet<string> {
  return ALLOWED_ANALYZE_BASENAMES[optionName];
}

function getInvalidAnalyzeBasenameMessage(optionName: AnalyzeFileOption): string {
  if (optionName === "--package-json") {
    return `--package-json only accepts files named ${SUPPORTED_PACKAGE_JSON_BASENAME}.`;
  }

  if (optionName === "--composer-lock") {
    return `--composer-lock only accepts files named ${COMPOSER_LOCKFILE_BASENAME}.`;
  }

  if (optionName === "--python-lock") {
    return "--python-lock only accepts files named uv.lock, poetry.lock, or requirements.txt.";
  }

  if (optionName === "--wordpress-plugins") {
    return `--wordpress-plugins only accepts files named ${WORDPRESS_PLUGINS_BASENAME}.`;
  }

  if (optionName === "--wordpress-themes") {
    return `--wordpress-themes only accepts files named ${WORDPRESS_THEMES_BASENAME}.`;
  }

  return "--lockfile only accepts package-lock.json, pnpm-lock.yaml, yarn.lock, bun.lock, composer.lock, uv.lock, poetry.lock, or requirements.txt.";
}

function validateAnalyzeBasename(optionName: AnalyzeFileOption, fileName: string): void {
  if (isForbiddenUploadBasename(fileName)) {
    fail(`Refusing to send sensitive file via ${optionName}: ${fileName}`);
  }

  if (fileName === "bun.lockb") {
    fail("bun.lockb is not supported. Use bun.lock text format instead.");
  }

  if (!getAllowedAnalyzeBasenames(optionName).has(fileName)) {
    fail(getInvalidAnalyzeBasenameMessage(optionName));
  }
}

/**
 * The name is checked again on the file that is read. Otherwise a link named package.json could
 * send any file it points to, such as an .npmrc.
 */
function validateAnalyzeFilePath(
  optionName: AnalyzeFileOption,
  filePath: string,
  resolveRealPathFn: ResolveRealPathFn,
): void {
  const fileName = path.basename(filePath);
  validateAnalyzeBasename(optionName, fileName);

  const realFileName = path.basename(resolveRealPathFn(filePath));
  if (realFileName !== fileName) {
    fail(
      `Refusing to send a file via ${optionName} that is a link to a file with another name: ${fileName} -> ${realFileName}`,
    );
  }
}

/**
 * Takes user names, passwords and queries out of addresses, such as that of a private index in a
 * requirements.txt. The service needs none of them.
 */
export function removeCredentials(content: string): string {
  // First on their own, because a password can hold the characters that end an address below.
  const withoutUsers = content.replace(/:\/\/[^\s/"]*@/g, "://");

  return withoutUsers.replace(/[^\s"']+/g, (word) => {
    if (!word.includes("://")) {
      return word;
    }
    const [address, ...fragment] = word.split("#");
    const [location] = address.split("?");
    return [location, ...fragment].join("#");
  });
}

export function createAnalyzePayload(
  options: CommandOptions,
  readTextFn: ReadTextFn = readText,
  resolveRealPathFn: ResolveRealPathFn = resolveRealPath,
): JsonObject {
  const lockfile = typeof options.lockfile === "string" ? options.lockfile : undefined;
  const packageJson = typeof options.packageJson === "string" ? options.packageJson : undefined;
  const composerLock = typeof options.composerLock === "string" ? options.composerLock : undefined;
  const pythonLock = typeof options.pythonLock === "string" ? options.pythonLock : undefined;
  const wordpressPlugins =
    typeof options.wordpressPlugins === "string" ? options.wordpressPlugins : undefined;
  const wordpressThemes =
    typeof options.wordpressThemes === "string" ? options.wordpressThemes : undefined;
  const explicitManager = typeof options.manager === "string" ? options.manager : undefined;
  const manager = explicitManager ?? (lockfile ? inferManager(lockfile) : null);

  const files = [
    lockfile,
    packageJson,
    composerLock,
    pythonLock,
    wordpressPlugins,
    wordpressThemes,
  ];

  if (!files.some(Boolean)) {
    fail(
      "Provide --lockfile, --composer-lock, --python-lock, --wordpress-plugins, --wordpress-themes and/or --package-json.",
    );
  }

  if (lockfile) {
    validateAnalyzeFilePath("--lockfile", lockfile, resolveRealPathFn);
  }

  if (packageJson) {
    validateAnalyzeFilePath("--package-json", packageJson, resolveRealPathFn);
  }

  if (composerLock) {
    validateAnalyzeFilePath("--composer-lock", composerLock, resolveRealPathFn);
  }

  if (pythonLock) {
    validateAnalyzeFilePath("--python-lock", pythonLock, resolveRealPathFn);
  }

  if (wordpressPlugins) {
    validateAnalyzeFilePath("--wordpress-plugins", wordpressPlugins, resolveRealPathFn);
  }

  if (wordpressThemes) {
    validateAnalyzeFilePath("--wordpress-themes", wordpressThemes, resolveRealPathFn);
  }

  if (lockfile && !manager) {
    fail("Could not infer package manager. Pass --manager explicitly.");
  }

  if (manager && !PACKAGE_MANAGERS.includes(manager)) {
    fail(`--manager must be one of ${PACKAGE_MANAGERS.join(", ")}.`);
  }

  const language = lockfile ? getLanguage(inferManager(lockfile) as string) : undefined;

  if (manager && language && getLanguage(manager) !== language) {
    fail(
      "--manager does not match the lockfile. composer goes with a composer.lock, and uv, poetry and pip with a file of Python.",
    );
  }

  if (language === "composer" && composerLock) {
    fail("Pass the composer.lock only once.");
  }

  if (language === "python" && pythonLock) {
    fail("Pass only one file of Python.");
  }

  if (options.installSize && !packageJson && language !== "npm") {
    fail(
      "--install-size needs an npm lockfile or package.json. Packagist, PyPI and WordPress are not measured.",
    );
  }

  if (options.metadataCheck && !packageJson) {
    fail("--metadata-check requires --package-json.");
  }

  const payload: JsonObject = {};

  if (lockfile) {
    const content = readTextFn(lockfile);
    payload.lockfileContent = language === "python" ? removeCredentials(content) : content;
    payload.manager = manager as string;
  }

  if (packageJson) {
    payload.packageJsonContent = readTextFn(packageJson);
  }

  if (composerLock) {
    payload.composerLockContent = readTextFn(composerLock);
  }

  if (pythonLock) {
    payload.pythonLockContent = removeCredentials(readTextFn(pythonLock));
  }

  if (wordpressPlugins) {
    payload.wordpressPluginsContent = readTextFn(wordpressPlugins);
  }

  if (wordpressThemes) {
    payload.wordpressThemesContent = readTextFn(wordpressThemes);
  }

  if (options.metadataCheck || options.installSize) {
    payload.options = {
      ...(options.metadataCheck ? { enableMetadataCheck: true } : {}),
      ...(options.installSize ? { enableInstallSize: true } : {}),
    };
  }

  return payload;
}
