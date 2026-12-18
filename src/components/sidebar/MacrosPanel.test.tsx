import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { MacroModal } from "./MacroModal";
import { MacrosPanel } from "./MacrosPanel";
import {
  normalizeSequenceForPty,
  validateMacroShortcut,
  type MacroRecord,
} from "./macroTypes";

const EXISTING_MACROS: MacroRecord[] = [
  {
    id: "m-1",
    name: "Check Disk",
    sequence: "df -h\n",
    shortcut: "Ctrl+Shift+D",
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
  },
];

describe("WC-010 Macro System", () => {
  it("validates duplicate, reserved, and TUI-unsafe shortcuts", () => {
    expect(
      validateMacroShortcut("Ctrl+Shift+D", EXISTING_MACROS, null).error,
    ).toMatch(/already assigned/i);

    expect(
      validateMacroShortcut("Ctrl+Shift+B", EXISTING_MACROS, null).error,
    ).toMatch(/reserved/i);

    for (const unsafe of [
      "Ctrl+A",
      "Ctrl+C",
      "Ctrl+E",
      "Ctrl+K",
      "Ctrl+U",
      "Ctrl+X",
    ]) {
      expect(
        validateMacroShortcut(unsafe, EXISTING_MACROS, null).error,
      ).toMatch(/terminal\/TUI/i);
    }

    expect(
      validateMacroShortcut("alt+k", EXISTING_MACROS, null),
    ).toEqual({ normalized: "Alt+K", error: null });

    expect(normalizeSequenceForPty("cd /var/log\nls -la\n")).toBe(
      "cd /var/log\rls -la\r",
    );
  });

  it("shows live shortcut conflict validation in MacroModal and saves valid recorded macro", async () => {
    const user = userEvent.setup();
    const onSave = vi.fn().mockResolvedValue(undefined);

    render(
      <MacroModal
        open={true}
        editingMacro={null}
        initialSequence={"uptime\nfree -m\n"}
        existingMacros={EXISTING_MACROS}
        onSave={onSave}
        onClose={vi.fn()}
      />,
    );

    const nameInput = screen.getByLabelText("Name");
    const seqInput = screen.getByLabelText("Command / Keystroke Sequence");
    const shortcutInput = screen.getByLabelText("Keyboard Shortcut (optional)");

    expect(seqInput).toHaveValue("uptime\nfree -m\n");

    await user.type(nameInput, "Health Check");
    await user.type(shortcutInput, "Ctrl+Shift+D");

    expect(screen.getByRole("alert")).toHaveTextContent(
      /already assigned to 'Check Disk'/i,
    );
    expect(screen.getByRole("button", { name: /Save Macro/i })).toBeDisabled();

    await user.clear(shortcutInput);
    await user.type(shortcutInput, "Ctrl+Shift+H");
    expect(screen.getByRole("button", { name: /Save Macro/i })).toBeEnabled();

    await user.click(screen.getByRole("button", { name: /Save Macro/i }));

    await waitFor(() => {
      expect(onSave).toHaveBeenCalledWith(
        {
          name: "Health Check",
          sequence: "uptime\nfree -m\n",
          shortcut: "Ctrl+Shift+H",
        },
        null,
      );
    });
  });

  it("executes a macro on double-click and supports start/stop recording controls", async () => {
    const user = userEvent.setup();
    const onExecute = vi.fn();
    const onStartRecording = vi.fn();
    const onStopRecording = vi.fn();

    const { rerender } = render(
      <MacrosPanel
        macros={EXISTING_MACROS}
        isRecording={false}
        recordedLength={0}
        hasActiveSession={true}
        notice={null}
        onNewMacro={vi.fn()}
        onEditMacro={vi.fn()}
        onDeleteMacro={vi.fn()}
        onExecuteMacro={onExecute}
        onStartRecording={onStartRecording}
        onStopRecording={onStopRecording}
        onClearNotice={vi.fn()}
      />,
    );

    await user.dblClick(screen.getByText("Check Disk"));
    expect(onExecute).toHaveBeenCalledWith(EXISTING_MACROS[0]);

    await user.click(screen.getByRole("button", { name: "Record macro" }));
    expect(onStartRecording).toHaveBeenCalledTimes(1);

    rerender(
      <MacrosPanel
        macros={EXISTING_MACROS}
        isRecording={true}
        recordedLength={14}
        hasActiveSession={true}
        notice={null}
        onNewMacro={vi.fn()}
        onEditMacro={vi.fn()}
        onDeleteMacro={vi.fn()}
        onExecuteMacro={onExecute}
        onStartRecording={onStartRecording}
        onStopRecording={onStopRecording}
        onClearNotice={vi.fn()}
      />,
    );

    await user.click(
      screen.getByRole("button", { name: "Stop recording macro" }),
    );
    expect(onStopRecording).toHaveBeenCalledTimes(1);
  });
});
