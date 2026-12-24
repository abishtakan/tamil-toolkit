import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { ErrorBoundary } from "../components/common/ErrorBoundary";
import { SRC } from "./tsx-scan";

describe("app resilience", () => {
  it("contains a failed tool and offers an engine retry", () => {
    expect(ErrorBoundary.getDerivedStateFromError()).toEqual({ failed: true });
    const app = readFileSync(`${SRC}App.tsx`, "utf-8");
    expect(app).toContain("<ErrorBoundary key={activeTool}>");
    expect(app).toContain("onClick={startEngine}");
  });
});
