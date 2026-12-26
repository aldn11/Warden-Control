import { describe, expect, it } from "vitest";
import {
  isShiftEnterNewline,
  TERMINAL_SHIFT_ENTER_SEQUENCE,
} from "./shortcuts";

describe("Shift+Enter terminal newline helper", () => {
  it("matches plain Shift+Enter and ignores other modifier combinations", () => {
    expect(
      isShiftEnterNewline(
        new KeyboardEvent("keydown", { key: "Enter", shiftKey: true }),
      ),
    ).toBe(true);
    expect(
      isShiftEnterNewline(
        new KeyboardEvent("keydown", { key: "Enter", shiftKey: false }),
      ),
    ).toBe(false);
    expect(
      isShiftEnterNewline(
        new KeyboardEvent("keydown", {
          key: "Enter",
          shiftKey: true,
          ctrlKey: true,
        }),
      ),
    ).toBe(false);
    expect(
      isShiftEnterNewline(
        new KeyboardEvent("keydown", {
          key: "Enter",
          shiftKey: true,
          altKey: true,
        }),
      ),
    ).toBe(false);
    expect(
      isShiftEnterNewline(
        new KeyboardEvent("keydown", {
          key: "Enter",
          shiftKey: true,
          metaKey: true,
        }),
      ),
    ).toBe(false);
    expect(TERMINAL_SHIFT_ENTER_SEQUENCE).toBe("\x1b\r");
  });
});
