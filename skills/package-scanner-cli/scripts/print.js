"use strict";
Object.defineProperty(exports, "__esModule", { value: true });
exports.printUsage = printUsage;
exports.printJson = printJson;
const defaultWriteStdout = (text) => {
    process.stdout.write(text);
};
function printUsage(write = defaultWriteStdout) {
    const usage = `PackageScanner CLI helper

Usage:
  node scripts/package_scanner.js <command> [options]

Commands:
  health
  search --name <package> [--version <version>] [--ecosystem <npm|composer|pypi>]
  metadata --name <package> [--version <version>] [--ecosystem <npm|composer|pypi>]
  vulnerabilities --name <package> [--version <version>] [--ecosystem <npm|composer|pypi|wordpress-plugins|wordpress-themes>]
  report --analysis-id <id>
  install-size --analysis-id <id> [--limit <1-100>]
  analyze [--lockfile <path>] [--composer-lock <path>] [--python-lock <path>] [--wordpress-plugins <path>] [--wordpress-themes <path>] [--package-json <path>] [--manager <npm|pnpm|yarn|bun|composer|uv|poetry|pip>] [--metadata-check] [--install-size]

Common options:
  --base-url <url>   PackageScanner API base URL (HTTPS, or HTTP on localhost)
  --timeout <secs>   Request timeout in seconds (default: 120, at most 3600)
  --help             Show this message
`;
    write(`${usage}\n`);
}
function printJson(payload, write = defaultWriteStdout) {
    write(`${JSON.stringify(payload, null, 2)}\n`);
}
