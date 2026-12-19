import { afterEach, describe, expect, it, vi } from "vitest";
import { invokeOrDevMock, safeInvoke, subscribeTauriEvent } from "./tauri";

const listenMock = vi.fn();

vi.mock("@tauri-apps/api/event", () => ({
  listen: (...args: unknown[]) => listenMock(...args),
}));

describe("invokeOrDevMock", () => {
  afterEach(() => {
    vi.unstubAllEnvs();
    vi.restoreAllMocks();
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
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

describe("safeInvoke", () => {
  afterEach(() => {
    vi.unstubAllEnvs();
  });

  it("fails closed in production when the Tauri runtime is unavailable", async () => {
    vi.stubEnv("DEV", false);

    await expect(safeInvoke("bookmarks_list")).rejects.toThrow(
      /Tauri IPC bridge unavailable.*bookmarks_list/,
    );
  });

  it("returns null in DEV browser mode when outside Tauri", async () => {
    vi.stubEnv("DEV", true);

    await expect(safeInvoke("bookmarks_list")).resolves.toBeNull();
  });
});

describe("subscribeTauriEvent", () => {
  afterEach(() => {
    listenMock.mockReset();
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
  });

  it("immediately calls unlisten if unsubscribed before listen() resolves", async () => {
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
    const unlistenSpy = vi.fn();
    let resolveListen!: (fn: () => void) => void;
    listenMock.mockReturnValue(
      new Promise<() => void>((resolve) => {
        resolveListen = resolve;
      }),
    );

    const handler = vi.fn();
    const unsubscribe = subscribeTauriEvent<string>("audit-event", handler);

    // Unmount before Tauri listen() resolves
    unsubscribe();
    resolveListen(unlistenSpy);

    await vi.waitFor(() => {
      expect(unlistenSpy).toHaveBeenCalledTimes(1);
    });
    expect(handler).not.toHaveBeenCalled();
  });
});
