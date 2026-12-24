import fs from "node:fs";

export function readText(filePath: string): string {
  return fs.readFileSync(filePath, "utf8");
}

/** The file a path leads to once every symbolic link is followed. A path that has none is returned unchanged. */
export function resolveRealPath(filePath: string): string {
  try {
    return fs.realpathSync(filePath);
  } catch {
    // Reading the file reports what is wrong with the path.
    return filePath;
  }
}
