import path from "node:path";

import {
  COMPOSER_LOCKFILE_BASENAME,
  FORBIDDEN_UPLOAD_BASENAMES,
  FORBIDDEN_UPLOAD_PATTERNS,
  LOCKFILE_TO_MANAGER,
  PACKAGE_MANAGERS,
  SUPPORTED_PACKAGE_JSON_BASENAME,
  SUPPORTED_LOCKFILE_NAMES,
} from "./constants";
import { fail } from "./cli_error";
import { readText, resolveRealPath } from "./read_text";
import type { CommandOptions, JsonObject, ReadTextFn, ResolveRealPathFn } from "./types";

type AnalyzeFileOption = "--lockfile" | "--package-json" | "--composer-lock";

const ALLOWED_ANALYZE_BASENAMES: Record<AnalyzeFileOption, ReadonlySet<string>> = {
  "--lockfile": SUPPORTED_LOCKFILE_NAMES,
  "--package-json": new Set([SUPPORTED_PACKAGE_JSON_BASENAME]),
  "--composer-lock": new Set([COMPOSER_LOCKFILE_BASENAME]),
};

export function inferManager(lockfilePath: string): string | null {
  const fileName = path.basename(lockfilePath);
  return Object.hasOwn(LOCKFILE_TO_MANAGER, fileName) ? LOCKFILE_TO_MANAGER[fileName] : null;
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

  return "--lockfile only accepts package-lock.json, pnpm-lock.yaml, yarn.lock, bun.lock, or composer.lock.";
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

export function createAnalyzePayload(
  options: CommandOptions,
  readTextFn: ReadTextFn = readText,
  resolveRealPathFn: ResolveRealPathFn = resolveRealPath,
): JsonObject {
  const lockfile = typeof options.lockfile === "string" ? options.lockfile : undefined;
  const packageJson = typeof options.packageJson === "string" ? options.packageJson : undefined;
  const composerLock = typeof options.composerLock === "string" ? options.composerLock : undefined;
  const explicitManager = typeof options.manager === "string" ? options.manager : undefined;
  const manager = explicitManager ?? (lockfile ? inferManager(lockfile) : null);

  if (!lockfile && !packageJson && !composerLock) {
    fail("Provide --lockfile, --composer-lock and/or --package-json.");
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

  if (lockfile && !manager) {
    fail("Could not infer package manager. Pass --manager explicitly.");
  }

  if (manager && !PACKAGE_MANAGERS.has(manager)) {
    fail("--manager must be one of npm, pnpm, yarn, bun, composer.");
  }

  const isComposerLockfile = lockfile !== undefined && inferManager(lockfile) === "composer";

  if (lockfile && isComposerLockfile !== (manager === "composer")) {
    fail("--manager composer goes with a composer.lock, and with no other lockfile.");
  }

  if (isComposerLockfile && composerLock) {
    fail("Pass the composer.lock only once.");
  }

  if (options.installSize && !packageJson && (!lockfile || isComposerLockfile)) {
    fail(
      "--install-size needs an npm lockfile or package.json. Packagist does not tell the sizes.",
    );
  }

  if (options.metadataCheck && !packageJson) {
    fail("--metadata-check requires --package-json.");
  }

  const payload: JsonObject = {};

  if (lockfile) {
    payload.lockfileContent = readTextFn(lockfile);
    payload.manager = manager as string;
  }

  if (packageJson) {
    payload.packageJsonContent = readTextFn(packageJson);
  }

  if (composerLock) {
    payload.composerLockContent = readTextFn(composerLock);
  }

  if (options.metadataCheck || options.installSize) {
    payload.options = {
      ...(options.metadataCheck ? { enableMetadataCheck: true } : {}),
      ...(options.installSize ? { enableInstallSize: true } : {}),
    };
  }

  return payload;
}
