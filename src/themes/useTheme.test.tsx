import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { App } from "../App";
import { BUILTIN_THEMES, TOKYO_NIGHT_THEME } from "./builtins";
import { toXtermTheme } from "./tokens";

describe("WC-002 Theme Engine", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it("exposes 5 builtin themes and maps xterm theme palette", () => {
    expect(BUILTIN_THEMES).toHaveLength(5);
    const xtermTheme = toXtermTheme(TOKYO_NIGHT_THEME);
    expect(xtermTheme.background).toBe(TOKYO_NIGHT_THEME.ui.bg);
    expect(xtermTheme.foreground).toBe(TOKYO_NIGHT_THEME.ui.fg);
    expect(xtermTheme.red).toBe(TOKYO_NIGHT_THEME.ansi.red);
  });

  it("opens theme selector and switches to Nord theme updating CSS variables", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole("button", { name: "Selecionar tema" }));
    expect(screen.getByRole("dialog", { name: "Selecionar tema" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Nord/i }));
    expect(
      document.documentElement.style.getPropertyValue("--wc-bg"),
    ).toBe("#2e3440");

    await user.keyboard("{Escape}");
    expect(
      screen.queryByRole("dialog", { name: "Selecionar tema" }),
    ).not.toBeInTheDocument();
  });
});
