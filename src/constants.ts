export const DEFAULT_BASE_URL = "https://www.package-scanner.dev/api";

export const PACKAGE_MANAGERS = ["npm", "pnpm", "yarn", "bun", "composer", "uv", "poetry", "pip"];

/** Where a package is looked up by name. Without one, the service goes by the form of the name. */
export const ECOSYSTEMS = ["npm", "composer", "pypi"];

export const LOCKFILE_TO_MANAGER: Record<string, string> = {
  "package-lock.json": "npm",
  "pnpm-lock.yaml": "pnpm",
  "yarn.lock": "yarn",
  "bun.lock": "bun",
  "composer.lock": "composer",
  "uv.lock": "uv",
  "poetry.lock": "poetry",
  "requirements.txt": "pip",
};

export const SUPPORTED_PACKAGE_JSON_BASENAME = "package.json";
export const COMPOSER_LOCKFILE_BASENAME = "composer.lock";
export const PYTHON_LOCKFILE_BASENAMES = ["uv.lock", "poetry.lock", "requirements.txt"];
export const SUPPORTED_LOCKFILE_NAMES = new Set(Object.keys(LOCKFILE_TO_MANAGER));

export const FORBIDDEN_UPLOAD_BASENAMES = new Set([
  ".npmrc",
  ".env",
  // Holds the credentials of Composer.
  "auth.json",
  "credentials.json",
  "id_rsa",
  "id_dsa",
  "id_ecdsa",
  "id_ed25519",
]);

export const FORBIDDEN_UPLOAD_PATTERNS = [/^\.env(\..+)?$/];
