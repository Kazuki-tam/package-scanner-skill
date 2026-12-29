"use strict";
Object.defineProperty(exports, "__esModule", { value: true });
exports.FORBIDDEN_UPLOAD_PATTERNS = exports.FORBIDDEN_UPLOAD_BASENAMES = exports.SUPPORTED_LOCKFILE_NAMES = exports.WORDPRESS_THEMES_BASENAME = exports.WORDPRESS_PLUGINS_BASENAME = exports.PYTHON_LOCKFILE_BASENAMES = exports.COMPOSER_LOCKFILE_BASENAME = exports.SUPPORTED_PACKAGE_JSON_BASENAME = exports.LOCKFILE_TO_MANAGER = exports.WORDPRESS_ECOSYSTEMS = exports.ECOSYSTEMS = exports.PACKAGE_MANAGERS = exports.DEFAULT_BASE_URL = void 0;
exports.DEFAULT_BASE_URL = "https://www.package-scanner.dev/api";
exports.PACKAGE_MANAGERS = ["npm", "pnpm", "yarn", "bun", "composer", "uv", "poetry", "pip"];
/** Where a package is looked up by name. Without one, the service goes by the form of the name. */
exports.ECOSYSTEMS = ["npm", "composer", "pypi"];
/** Only their vulnerabilities are known. No list has the malware among them. */
exports.WORDPRESS_ECOSYSTEMS = ["wordpress-plugins", "wordpress-themes"];
exports.LOCKFILE_TO_MANAGER = {
    "package-lock.json": "npm",
    "pnpm-lock.yaml": "pnpm",
    "yarn.lock": "yarn",
    "bun.lock": "bun",
    "composer.lock": "composer",
    "uv.lock": "uv",
    "poetry.lock": "poetry",
    "requirements.txt": "pip",
};
exports.SUPPORTED_PACKAGE_JSON_BASENAME = "package.json";
exports.COMPOSER_LOCKFILE_BASENAME = "composer.lock";
exports.PYTHON_LOCKFILE_BASENAMES = ["uv.lock", "poetry.lock", "requirements.txt"];
/** WP-CLI leaves the names of its lists open. Fixed ones keep any other file from being sent. */
exports.WORDPRESS_PLUGINS_BASENAME = "wp-plugins.json";
exports.WORDPRESS_THEMES_BASENAME = "wp-themes.json";
exports.SUPPORTED_LOCKFILE_NAMES = new Set(Object.keys(exports.LOCKFILE_TO_MANAGER));
exports.FORBIDDEN_UPLOAD_BASENAMES = new Set([
    ".npmrc",
    ".env",
    // Holds the credentials of Composer.
    "auth.json",
    // Holds the password of the database of WordPress.
    "wp-config.php",
    "credentials.json",
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
]);
exports.FORBIDDEN_UPLOAD_PATTERNS = [/^\.env(\..+)?$/];
