import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { TelemetryBar } from "./TelemetryBar";
import type { TelemetrySnapshot } from "./types";

describe("WC-008 TelemetryBar", () => {
  it("renders all 6 metrics for linux-standard hosts", () => {
    const snapshot: TelemetrySnapshot = {
      sessionId: "s-linux",
      hostProfile: "linux-standard",
      degraded: false,
      osName: "Arch Linux",
      username: "aldn",
      cpuPercent: 24.5,
      ramUsedBytes: 8 * 1024 * 1024 * 1024,
      ramTotalBytes: 16 * 1024 * 1024 * 1024,
      netRxBytesPerSec: 120 * 1024,
      netTxBytesPerSec: 45 * 1024,
      diskUsedBytes: 45 * 1024 * 1024 * 1024,
      diskTotalBytes: 100 * 1024 * 1024 * 1024,
      diskPercent: 45,
      notice: null,
    };

    render(<TelemetryBar sessionLabel="Prod (10.0.0.1:22)" telemetry={snapshot} />);

    expect(screen.getByText("Arch Linux")).toBeInTheDocument();
    expect(screen.getByText("CPU 24.5%")).toBeInTheDocument();
    expect(screen.getByText("RAM 8.0G/16G")).toBeInTheDocument();
    expect(screen.getByText("45K/s")).toBeInTheDocument();
    expect(screen.getByText("120K/s")).toBeInTheDocument();
    expect(screen.getByText("aldn")).toBeInTheDocument();
    expect(screen.getByText("Disk 45%")).toBeInTheDocument();
  });

  it("renders only available metrics cleanly on termux-android without errors", () => {
    const snapshot: TelemetrySnapshot = {
      sessionId: "s-termux",
      hostProfile: "termux-android",
      degraded: false,
      osName: "Termux 5.15",
      username: "u0_a241",
      cpuPercent: null,
      ramUsedBytes: 3 * 1024 * 1024 * 1024,
      ramTotalBytes: 8 * 1024 * 1024 * 1024,
      netRxBytesPerSec: null,
      netTxBytesPerSec: null,
      diskUsedBytes: null,
      diskTotalBytes: null,
      diskPercent: 52,
      notice: null,
    };

    render(<TelemetryBar sessionLabel="Pixel (192.168.1.9:8022)" telemetry={snapshot} />);

    expect(screen.getByText("Termux 5.15")).toBeInTheDocument();
    expect(screen.getByText("u0_a241")).toBeInTheDocument();
    expect(screen.getByText("Disk 52%")).toBeInTheDocument();
    expect(screen.queryByText(/CPU/)).not.toBeInTheDocument();
  });

  it("degrades silently on network devices or incompatible hosts", () => {
    const snapshot: TelemetrySnapshot = {
      sessionId: "s-net",
      hostProfile: "network-device",
      degraded: true,
      osName: null,
      username: null,
      cpuPercent: null,
      ramUsedBytes: null,
      ramTotalBytes: null,
      netRxBytesPerSec: null,
      netTxBytesPerSec: null,
      diskUsedBytes: null,
      diskTotalBytes: null,
      diskPercent: null,
      notice: "Telemetry unavailable for this host",
    };

    render(<TelemetryBar sessionLabel="MikroTik (192.168.88.1:22)" telemetry={snapshot} />);

    expect(
      screen.getByText(/MikroTik \(192\.168\.88\.1:22\) · Telemetry unavailable for this host/),
    ).toBeInTheDocument();
  });
});
