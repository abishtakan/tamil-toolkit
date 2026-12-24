import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { createUpdateController } from "../lib/update-controller";
import { SRC } from "./tsx-scan";

describe("service worker updates", () => {
  it("asks before reloading, however the new worker was activated", () => {
    const reload = vi.fn();
    const apply = vi.fn();
    const updates = createUpdateController(reload);
    updates.needRefresh(apply);
    expect(updates.isPending()).toBe(true);
    updates.controlled(); // another tab accepted the update
    expect(reload).not.toHaveBeenCalled();
    updates.accept();
    expect(reload).toHaveBeenCalledOnce();
    expect(apply).not.toHaveBeenCalled();
  });

  it("activates the waiting worker on accept and reloads once it takes control", () => {
    const reload = vi.fn();
    const apply = vi.fn();
    const updates = createUpdateController(reload);
    updates.needRefresh(apply);
    updates.accept();
    expect(apply).toHaveBeenCalledOnce();
    expect(reload).not.toHaveBeenCalled();
    updates.controlled();
    expect(reload).toHaveBeenCalledOnce();
  });

  it("is wired in prompt mode with offline caching", () => {
    const config = readFileSync(`${SRC}../vite.config.ts`, "utf-8");
    expect(config).toContain('registerType: "prompt"');
    expect(config).toContain("runtimeCaching");
    expect(config).toContain("navigateFallbackDenylist");
    expect(readFileSync(`${SRC}pwa.ts`, "utf-8")).toContain("onNeedReload");
  });
});
