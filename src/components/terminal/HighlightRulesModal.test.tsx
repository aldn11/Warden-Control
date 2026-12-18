import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { HighlightRulesModal } from "./HighlightRulesModal";
import { DEFAULT_HIGHLIGHT_RULES } from "./semanticHighlight";

describe("WC-009 HighlightRulesModal", () => {
  it("validates invalid regex and adds a valid custom highlight rule", async () => {
    const user = userEvent.setup();
    const onAddCustomRule = vi.fn();
    const onToggleRule = vi.fn();

    render(
      <HighlightRulesModal
        open={true}
        rules={DEFAULT_HIGHLIGHT_RULES}
        onToggleRule={onToggleRule}
        onAddCustomRule={onAddCustomRule}
        onDeleteRule={vi.fn()}
        onResetDefaults={vi.fn()}
        onClose={vi.fn()}
      />,
    );

    await user.type(screen.getByRole("textbox", { name: "Rule name" }), "HTTP 5xx");
    await user.type(screen.getByRole("textbox", { name: "Regex pattern" }), "(unclosed");
    await user.click(screen.getByRole("button", { name: /Add Rule/i }));

    expect(screen.getByRole("alert")).toHaveTextContent(/Invalid regex/i);
    expect(onAddCustomRule).not.toHaveBeenCalled();

    const patternInput = screen.getByRole("textbox", { name: "Regex pattern" });
    await user.clear(patternInput);
    await user.type(patternInput, "500|502|503");
    await user.click(screen.getByRole("button", { name: /Add Rule/i }));

    expect(onAddCustomRule).toHaveBeenCalledWith(
      expect.objectContaining({
        name: "HTTP 5xx",
        pattern: "500|502|503",
      }),
    );

    await user.click(screen.getByRole("checkbox", { name: "Toggle Error" }));
    expect(onToggleRule).toHaveBeenCalledWith("builtin-error");
  });
});
