import fs from "node:fs";

/** The service takes 12 MB for all files of a scan together. */
export const MAX_FILE_BYTES = 12 * 1024 * 1024;

/**
 * Reads a regular file of a size the service can take. The size is asked of the file that is
 * open, so it is the size of what is read.
 */
export function readText(filePath: string): string {
  const descriptor = fs.openSync(filePath, fs.constants.O_RDONLY | fs.constants.O_NONBLOCK);

  try {
    const stats = fs.fstatSync(descriptor);

    if (!stats.isFile()) {
      throw new Error(`Not a regular file: ${filePath}`);
    }
    if (stats.size > MAX_FILE_BYTES) {
      throw new Error(
        `File is larger than the limit of ${MAX_FILE_BYTES / 1024 / 1024} MB: ${filePath}`,
      );
    }

    return fs.readFileSync(descriptor, "utf8");
  } finally {
    fs.closeSync(descriptor);
  }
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
