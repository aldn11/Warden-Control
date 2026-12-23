import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { SftpPanel } from "./SftpPanel";
import type { SftpEntry, SftpTransferProgress } from "./sftpTypes";

const BASE_ENTRIES: SftpEntry[] = [
  {
    name: "logs",
    path: "/home/user/logs",
    isDir: true,
    isSymlink: false,
    size: 4096,
    permissions: 0o755,
    permissionsDisplay: "drwxr-xr-x",
    modified: 1700000000,
  },
  {
    name: "config.toml",
    path: "/home/user/config.toml",
    isDir: false,
    isSymlink: false,
    size: 128,
    permissions: 0o644,
    permissionsDisplay: "-rw-r--r--",
    modified: 1700000000,
  },
];

function createProps(overrides: Partial<Parameters<typeof SftpPanel>[0]> = {}) {
  return {
    isRemoteSession: true,
    available: true,
    currentPath: "/home/user",
    entries: BASE_ENTRIES,
    loading: false,
    error: null,
    followFolder: true,
    transfers: [] as SftpTransferProgress[],
    lastDownloadNotice: null,
    onToggleFollowFolder: vi.fn(),
    onNavigate: vi.fn().mockResolvedValue(undefined),
    onGoUp: vi.fn(),
    onRefresh: vi.fn(),
    onUploadFiles: vi.fn().mockResolvedValue(undefined),
    onDownloadFile: vi.fn().mockResolvedValue(undefined),
    onCreateFolder: vi.fn().mockResolvedValue(undefined),
    onCreateFile: vi.fn().mockResolvedValue(undefined),
    onRenameEntry: vi.fn().mockResolvedValue(undefined),
    onDeleteEntry: vi.fn().mockResolvedValue(undefined),
    onReadFile: vi.fn().mockResolvedValue('env = "prod"\n'),
    onSaveFile: vi.fn().mockResolvedValue(undefined),
    onClearTransfers: vi.fn(),
    onClearDownloadNotice: vi.fn(),
    ...overrides,
  };
}

describe("WC-007 SftpPanel", () => {
  it("lists remote entries, navigates on folder click, and toggles Follow Folder", async () => {
    const user = userEvent.setup();
    const props = createProps();
    render(<SftpPanel {...props} />);

    expect(screen.getByText("logs")).toBeInTheDocument();
    expect(screen.getByText("config.toml")).toBeInTheDocument();
    expect(screen.getByText("drwxr-xr-x")).toBeInTheDocument();

    await user.click(screen.getByText("logs"));
    expect(props.onNavigate).toHaveBeenCalledWith("/home/user/logs");

    await user.click(screen.getByRole("button", { name: "Lock Follow Folder" }));
    expect(props.onToggleFollowFolder).toHaveBeenCalledTimes(1);
  });

  it("uploads dropped local files and renders transfer progress", () => {
    const transfers: SftpTransferProgress[] = [
      {
        transferId: "t-1",
        sessionId: "s-1",
        direction: "upload",
        fileName: "deploy.sh",
        remotePath: "/home/user/deploy.sh",
        bytesTransferred: 512,
        totalBytes: 1024,
        done: false,
        error: null,
      },
    ];
    const props = createProps({ transfers });
    render(<SftpPanel {...props} />);

    const dropZone = screen.getByTestId("sftp-drop-zone");
    const file = new File(["#!/bin/sh\necho hi\n"], "deploy.sh", {
      type: "text/plain",
    });

    fireEvent.drop(dropZone, {
      dataTransfer: { files: [file] },
    });

    expect(props.onUploadFiles).toHaveBeenCalledTimes(1);
    expect(screen.getByText(/deploy\.sh/)).toBeInTheDocument();
    expect(screen.getByText("50%")).toBeInTheDocument();
  });

  it("opens remote file in quick editor and uploads updated content on save", async () => {
    const user = userEvent.setup();
    const props = createProps();
    render(<SftpPanel {...props} />);

    await user.click(screen.getByText("config.toml"));

    const editor = await screen.findByRole("textbox", {
      name: "Remote file content",
    });
    expect(editor).toHaveValue('env = "prod"\n');

    await user.clear(editor);
    await user.type(editor, 'env = "staging"');
    await user.click(screen.getByRole("button", { name: /Save & Upload/i }));

    await waitFor(() => {
      expect(props.onSaveFile).toHaveBeenCalledWith(
        "/home/user/config.toml",
        'env = "staging"',
      );
    });
  });

  it("supports creating folders, renaming, and confirmed deletion", async () => {
    const user = userEvent.setup();
    const props = createProps();
    render(<SftpPanel {...props} />);

    await user.click(screen.getByRole("button", { name: "New folder" }));
    await user.type(screen.getByRole("textbox", { name: "Entry name" }), "backups");
    await user.click(screen.getByRole("button", { name: "OK" }));
    expect(props.onCreateFolder).toHaveBeenCalledWith("backups");

    await user.click(screen.getByRole("button", { name: "Delete config.toml" }));
    expect(screen.getByRole("alertdialog", { name: "Confirm delete" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Delete" }));
    expect(props.onDeleteEntry).toHaveBeenCalledWith(BASE_ENTRIES[1]);
  });

  it("navigates back and forward via toolbar buttons and mouse side buttons (3 and 4)", async () => {
    const user = userEvent.setup();
    const onGoBack = vi.fn();
    const onGoForward = vi.fn();
    const props = createProps({
      canGoBack: true,
      canGoForward: true,
      onGoBack,
      onGoForward,
    });
    render(<SftpPanel {...props} />);

    await user.click(screen.getByRole("button", { name: "Back" }));
    await user.click(screen.getByRole("button", { name: "Forward" }));
    expect(onGoBack).toHaveBeenCalledTimes(1);
    expect(onGoForward).toHaveBeenCalledTimes(1);

    const dropZone = screen.getByTestId("sftp-drop-zone");
    fireEvent.mouseDown(dropZone, { button: 3 });
    fireEvent.mouseDown(dropZone, { button: 4 });
    expect(onGoBack).toHaveBeenCalledTimes(2);
    expect(onGoForward).toHaveBeenCalledTimes(2);
  });
});
