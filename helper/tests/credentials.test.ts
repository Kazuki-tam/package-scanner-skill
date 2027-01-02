import { describe, expect, it } from "vitest";

import { removeCredentials } from "../src/credentials";
/** The command line tool reads the same cases, so that both stay alike. */
import FILES from "../../tests/address-cases.json";

describe("removeCredentials", () => {
  it.each(FILES)("reads $name", ({ content, expected }) => {
    expect(removeCredentials(content)).toBe(expected);
  });

  it("reads a crafted file at once", () => {
    const start = performance.now();
    for (const part of ["://", "://?(", "%3A%2F%2F", "%3F", "(", "\\/"]) {
      removeCredentials(`://?${part.repeat(100_000)}`);
    }
    expect(performance.now() - start).toBeLessThan(2_000);
  });
});
