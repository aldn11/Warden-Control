import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "./App";

describe("WC-001 Base Layout", () => {
  it("renders sidebar tabs, terminal workspace, and telemetry bar", () => {
    render(<App />);

    expect(screen.getByRole("tab", { name: "Sessões" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    expect(screen.getByRole("tab", { name: "SFTP" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Macros" })).toBeInTheDocument();
    expect(screen.getByLabelText("Área de terminais")).toBeInTheDocument();
    expect(screen.getByLabelText("Barra de telemetria")).toBeInTheDocument();
  });

  it("switches sidebar tabs, ignores Ctrl+B (tmux), and collapses with Ctrl+Shift+B", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole("tab", { name: "SFTP" }));
    expect(screen.getByRole("tab", { name: "SFTP" })).toHaveAttribute(
      "aria-selected",
      "true",
    );

    // Ctrl+B must pass through to terminal (tmux prefix) without collapsing sidebar
    await user.keyboard("{Control>}b{/Control}");
    expect(screen.getByLabelText("Barra lateral")).toBeInTheDocument();

    // Ctrl+Shift+B toggles sidebar collapse
    await user.keyboard("{Control>}{Shift>}B{/Shift}{/Control}");
    expect(screen.getByLabelText("Barra lateral recolhida")).toBeInTheDocument();

    await user.keyboard("{Control>}3{/Control}");
    expect(screen.getByRole("tab", { name: "Macros" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
  });
});
