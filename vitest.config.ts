import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    coverage: {
      provider: "v8",
      reporter: ["text"],
      include: ["src/**/*.ts"],
      // The run fails below these, so that a change cannot lower the coverage unnoticed.
      thresholds: { statements: 90, branches: 90, functions: 90, lines: 90 },
    },
  },
});
