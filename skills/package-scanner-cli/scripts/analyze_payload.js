"use strict";
var __importDefault = (this && this.__importDefault) || function (mod) {
    return (mod && mod.__esModule) ? mod : { "default": mod };
};
Object.defineProperty(exports, "__esModule", { value: true });
exports.inferManager = inferManager;
exports.createAnalyzePayload = createAnalyzePayload;
const node_path_1 = __importDefault(require("node:path"));
const constants_1 = require("./constants");
const cli_error_1 = require("./cli_error");
const read_text_1 = require("./read_text");
const ALLOWED_ANALYZE_BASENAMES = {
    "--lockfile": constants_1.SUPPORTED_LOCKFILE_NAMES,
    "--package-json": new Set([constants_1.SUPPORTED_PACKAGE_JSON_BASENAME]),
    "--composer-lock": new Set([constants_1.COMPOSER_LOCKFILE_BASENAME]),
};
function inferManager(lockfilePath) {
    const fileName = node_path_1.default.basename(lockfilePath);
    return Object.hasOwn(constants_1.LOCKFILE_TO_MANAGER, fileName) ? constants_1.LOCKFILE_TO_MANAGER[fileName] : null;
}
function isForbiddenUploadBasename(fileName) {
    return (constants_1.FORBIDDEN_UPLOAD_BASENAMES.has(fileName) ||
        constants_1.FORBIDDEN_UPLOAD_PATTERNS.some((pattern) => pattern.test(fileName)));
}
function getAllowedAnalyzeBasenames(optionName) {
    return ALLOWED_ANALYZE_BASENAMES[optionName];
}
function getInvalidAnalyzeBasenameMessage(optionName) {
    if (optionName === "--package-json") {
        return `--package-json only accepts files named ${constants_1.SUPPORTED_PACKAGE_JSON_BASENAME}.`;
    }
    if (optionName === "--composer-lock") {
        return `--composer-lock only accepts files named ${constants_1.COMPOSER_LOCKFILE_BASENAME}.`;
    }
    return "--lockfile only accepts package-lock.json, pnpm-lock.yaml, yarn.lock, bun.lock, or composer.lock.";
}
function validateAnalyzeBasename(optionName, fileName) {
    if (isForbiddenUploadBasename(fileName)) {
        (0, cli_error_1.fail)(`Refusing to send sensitive file via ${optionName}: ${fileName}`);
    }
    if (fileName === "bun.lockb") {
        (0, cli_error_1.fail)("bun.lockb is not supported. Use bun.lock text format instead.");
    }
    if (!getAllowedAnalyzeBasenames(optionName).has(fileName)) {
        (0, cli_error_1.fail)(getInvalidAnalyzeBasenameMessage(optionName));
    }
}
/**
 * The name is checked again on the file that is read. Otherwise a link named package.json could
 * send any file it points to, such as an .npmrc.
 */
function validateAnalyzeFilePath(optionName, filePath, resolveRealPathFn) {
    const fileName = node_path_1.default.basename(filePath);
    validateAnalyzeBasename(optionName, fileName);
    const realFileName = node_path_1.default.basename(resolveRealPathFn(filePath));
    if (realFileName !== fileName) {
        (0, cli_error_1.fail)(`Refusing to send a file via ${optionName} that is a link to a file with another name: ${fileName} -> ${realFileName}`);
    }
}
function createAnalyzePayload(options, readTextFn = read_text_1.readText, resolveRealPathFn = read_text_1.resolveRealPath) {
    const lockfile = typeof options.lockfile === "string" ? options.lockfile : undefined;
    const packageJson = typeof options.packageJson === "string" ? options.packageJson : undefined;
    const composerLock = typeof options.composerLock === "string" ? options.composerLock : undefined;
    const explicitManager = typeof options.manager === "string" ? options.manager : undefined;
    const manager = explicitManager ?? (lockfile ? inferManager(lockfile) : null);
    if (!lockfile && !packageJson && !composerLock) {
        (0, cli_error_1.fail)("Provide --lockfile, --composer-lock and/or --package-json.");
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
        (0, cli_error_1.fail)("Could not infer package manager. Pass --manager explicitly.");
    }
    if (manager && !constants_1.PACKAGE_MANAGERS.has(manager)) {
        (0, cli_error_1.fail)("--manager must be one of npm, pnpm, yarn, bun, composer.");
    }
    const isComposerLockfile = lockfile !== undefined && inferManager(lockfile) === "composer";
    if (lockfile && isComposerLockfile !== (manager === "composer")) {
        (0, cli_error_1.fail)("--manager composer goes with a composer.lock, and with no other lockfile.");
    }
    if (isComposerLockfile && composerLock) {
        (0, cli_error_1.fail)("Pass the composer.lock only once.");
    }
    if (options.installSize && !packageJson && (!lockfile || isComposerLockfile)) {
        (0, cli_error_1.fail)("--install-size needs an npm lockfile or package.json. Packagist does not tell the sizes.");
    }
    if (options.metadataCheck && !packageJson) {
        (0, cli_error_1.fail)("--metadata-check requires --package-json.");
    }
    const payload = {};
    if (lockfile) {
        payload.lockfileContent = readTextFn(lockfile);
        payload.manager = manager;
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
