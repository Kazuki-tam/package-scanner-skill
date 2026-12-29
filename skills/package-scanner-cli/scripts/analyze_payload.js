"use strict";
var __importDefault = (this && this.__importDefault) || function (mod) {
    return (mod && mod.__esModule) ? mod : { "default": mod };
};
Object.defineProperty(exports, "__esModule", { value: true });
exports.inferManager = inferManager;
exports.removeCredentials = removeCredentials;
exports.createAnalyzePayload = createAnalyzePayload;
const node_path_1 = __importDefault(require("node:path"));
const constants_1 = require("./constants");
const cli_error_1 = require("./cli_error");
const read_text_1 = require("./read_text");
const ALLOWED_ANALYZE_BASENAMES = {
    "--lockfile": constants_1.SUPPORTED_LOCKFILE_NAMES,
    "--package-json": new Set([constants_1.SUPPORTED_PACKAGE_JSON_BASENAME]),
    "--composer-lock": new Set([constants_1.COMPOSER_LOCKFILE_BASENAME]),
    "--python-lock": new Set(constants_1.PYTHON_LOCKFILE_BASENAMES),
    "--wordpress-plugins": new Set([constants_1.WORDPRESS_PLUGINS_BASENAME]),
    "--wordpress-themes": new Set([constants_1.WORDPRESS_THEMES_BASENAME]),
};
function inferManager(lockfilePath) {
    const fileName = node_path_1.default.basename(lockfilePath);
    return Object.hasOwn(constants_1.LOCKFILE_TO_MANAGER, fileName) ? constants_1.LOCKFILE_TO_MANAGER[fileName] : null;
}
function getLanguage(manager) {
    if (manager === "composer") {
        return "composer";
    }
    return ["uv", "poetry", "pip"].includes(manager) ? "python" : "npm";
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
    if (optionName === "--python-lock") {
        return "--python-lock only accepts files named uv.lock, poetry.lock, or requirements.txt.";
    }
    if (optionName === "--wordpress-plugins") {
        return `--wordpress-plugins only accepts files named ${constants_1.WORDPRESS_PLUGINS_BASENAME}.`;
    }
    if (optionName === "--wordpress-themes") {
        return `--wordpress-themes only accepts files named ${constants_1.WORDPRESS_THEMES_BASENAME}.`;
    }
    return "--lockfile only accepts package-lock.json, pnpm-lock.yaml, yarn.lock, bun.lock, composer.lock, uv.lock, poetry.lock, or requirements.txt.";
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
/**
 * Takes user names, passwords and queries out of addresses, such as that of a private index in a
 * requirements.txt. The service needs none of them.
 */
function removeCredentials(content) {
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
function createAnalyzePayload(options, readTextFn = read_text_1.readText, resolveRealPathFn = read_text_1.resolveRealPath) {
    const lockfile = typeof options.lockfile === "string" ? options.lockfile : undefined;
    const packageJson = typeof options.packageJson === "string" ? options.packageJson : undefined;
    const composerLock = typeof options.composerLock === "string" ? options.composerLock : undefined;
    const pythonLock = typeof options.pythonLock === "string" ? options.pythonLock : undefined;
    const wordpressPlugins = typeof options.wordpressPlugins === "string" ? options.wordpressPlugins : undefined;
    const wordpressThemes = typeof options.wordpressThemes === "string" ? options.wordpressThemes : undefined;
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
        (0, cli_error_1.fail)("Provide --lockfile, --composer-lock, --python-lock, --wordpress-plugins, --wordpress-themes and/or --package-json.");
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
        (0, cli_error_1.fail)("Could not infer package manager. Pass --manager explicitly.");
    }
    if (manager && !constants_1.PACKAGE_MANAGERS.includes(manager)) {
        (0, cli_error_1.fail)(`--manager must be one of ${constants_1.PACKAGE_MANAGERS.join(", ")}.`);
    }
    const language = lockfile ? getLanguage(inferManager(lockfile)) : undefined;
    if (manager && language && getLanguage(manager) !== language) {
        (0, cli_error_1.fail)("--manager does not match the lockfile. composer goes with a composer.lock, and uv, poetry and pip with a file of Python.");
    }
    if (language === "composer" && composerLock) {
        (0, cli_error_1.fail)("Pass the composer.lock only once.");
    }
    if (language === "python" && pythonLock) {
        (0, cli_error_1.fail)("Pass only one file of Python.");
    }
    if (options.installSize && !packageJson && language !== "npm") {
        (0, cli_error_1.fail)("--install-size needs an npm lockfile or package.json. Packagist, PyPI and WordPress are not measured.");
    }
    if (options.metadataCheck && !packageJson) {
        (0, cli_error_1.fail)("--metadata-check requires --package-json.");
    }
    const payload = {};
    if (lockfile) {
        const content = readTextFn(lockfile);
        payload.lockfileContent = language === "python" ? removeCredentials(content) : content;
        payload.manager = manager;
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
