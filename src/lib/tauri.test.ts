import { afterEach, describe, expect, it, vi } from "vitest";
import { invokeOrDevMock } from "./tauri";

describe("invokeOrDevMock", () => {
  afterEach(() => {
    vi.unstubAllEnvs();
  });

  it("throws an explicit error in production when the Tauri runtime is unavailable", async () => {
    vi.stubEnv("DEV", false);
    const devMock = vi.fn(() => "mock-value");

    await expect(
      invokeOrDevMock("vault_status", undefined, devMock),
    ).rejects.toThrow(/Tauri IPC bridge unavailable.*vault_status/);
    expect(devMock).not.toHaveBeenCalled();
  });

  it("executes the dev mock fallback in DEV mode when outside Tauri", async () => {
    vi.stubEnv("DEV", true);
    const result = await invokeOrDevMock("vault_status", undefined, () => ({
      unlocked: true,
    }));

    expect(result).toEqual({ unlocked: true });
  });
});
