import { useCallback, useEffect, useRef, useState } from "react";
import { invokeOrDevMock, safeInvoke } from "../../lib/tauri";
import {
  normalizeSequenceForPty,
  validateMacroShortcut,
  type MacroInput,
  type MacroRecord,
} from "./macroTypes";

export function useMacros(vaultUnlocked: boolean) {
  const [macros, setMacros] = useState<MacroRecord[]>([]);
  const [isRecording, setIsRecording] = useState(false);
  const [recordedBuffer, setRecordedBuffer] = useState("");
  const [lastExecutedNotice, setLastExecutedNotice] = useState<string | null>(
    null,
  );

  const isRecordingRef = useRef(isRecording);
  isRecordingRef.current = isRecording;
  const recordedBufferRef = useRef(recordedBuffer);
  recordedBufferRef.current = recordedBuffer;

  const refresh = useCallback(async () => {
    if (!vaultUnlocked) {
      setMacros([]);
      return;
    }
    try {
      const list = await safeInvoke<MacroRecord[]>("macros_list");
      if (list) {
        setMacros(list);
      }
    } catch {
      // Ignore transient errors while vault is locking
    }
  }, [vaultUnlocked]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const createMacro = useCallback(
    async (input: MacroInput): Promise<MacroRecord> => {
      const validation = validateMacroShortcut(
        input.shortcut ?? "",
        macros,
        null,
      );
      if (validation.error) {
        throw new Error(validation.error);
      }
      const payload: MacroInput = {
        name: input.name.trim(),
        sequence: input.sequence,
        shortcut: validation.normalized,
      };

      let createdViaMock = false;
      const created = await invokeOrDevMock<MacroRecord>(
        "macros_create",
        { input: payload },
        () => {
          createdViaMock = true;
          const now = new Date().toISOString();
          const mockRecord: MacroRecord = {
            id: crypto.randomUUID(),
            name: payload.name,
            sequence: payload.sequence,
            shortcut: payload.shortcut,
            createdAt: now,
            updatedAt: now,
          };
          setMacros((prev) => [...prev, mockRecord]);
          return mockRecord;
        },
      );
      if (!createdViaMock) {
        await refresh();
      }
      return created;
    },
    [macros, refresh],
  );

  const updateMacro = useCallback(
    async (id: string, input: MacroInput): Promise<MacroRecord> => {
      const validation = validateMacroShortcut(
        input.shortcut ?? "",
        macros,
        id,
      );
      if (validation.error) {
        throw new Error(validation.error);
      }
      const payload: MacroInput = {
        name: input.name.trim(),
        sequence: input.sequence,
        shortcut: validation.normalized,
      };

      let updatedViaMock = false;
      const updated = await invokeOrDevMock<MacroRecord>(
        "macros_update",
        { id, input: payload },
        () => {
          updatedViaMock = true;
          const now = new Date().toISOString();
          const existing = macros.find((m) => m.id === id);
          if (!existing) {
            throw new Error("Macro not found");
          }
          const nextRecord: MacroRecord = {
            ...existing,
            name: payload.name,
            sequence: payload.sequence,
            shortcut: payload.shortcut,
            updatedAt: now,
          };
          setMacros((prev) => prev.map((m) => (m.id === id ? nextRecord : m)));
          return nextRecord;
        },
      );
      if (!updatedViaMock) {
        await refresh();
      }
      return updated;
    },
    [macros, refresh],
  );

  const deleteMacro = useCallback(
    async (id: string): Promise<void> => {
      let deletedViaMock = false;
      await invokeOrDevMock<void>("macros_delete", { id }, () => {
        deletedViaMock = true;
        setMacros((prev) => prev.filter((m) => m.id !== id));
      });
      if (!deletedViaMock) {
        await refresh();
      }
    },
    [refresh],
  );

  const startRecording = useCallback(() => {
    setRecordedBuffer("");
    recordedBufferRef.current = "";
    setIsRecording(true);
    isRecordingRef.current = true;
  }, []);

  const stopRecording = useCallback((): string => {
    const captured = recordedBufferRef.current;
    setIsRecording(false);
    isRecordingRef.current = false;
    setRecordedBuffer("");
    recordedBufferRef.current = "";
    return captured;
  }, []);

  const appendRecordedInput = useCallback((data: string) => {
    if (!isRecordingRef.current) return;
    // Normalize CR from terminal typing into LF for readable editing in the modal
    const normalized = data.replace(/\r/g, "\n");
    recordedBufferRef.current += normalized;
    setRecordedBuffer(recordedBufferRef.current);
  }, []);

  const executeMacro = useCallback(
    async (macro: MacroRecord, activeSessionId: string | null) => {
      if (!activeSessionId) {
        setLastExecutedNotice("Open a terminal tab before running a macro");
        return;
      }
      const ptyData = normalizeSequenceForPty(macro.sequence);
      try {
        await invokeOrDevMock<void>(
          "session_write_input",
          {
            sessionId: activeSessionId,
            data: ptyData,
          },
          () => undefined,
        );
        setLastExecutedNotice(`Executed "${macro.name}"`);
      } catch (err) {
        const message =
          err instanceof Error ? err.message : "Failed to execute macro";
        setLastExecutedNotice(message);
      }
    },
    [],
  );

  return {
    macros,
    isRecording,
    recordedBuffer,
    lastExecutedNotice,
    clearNotice: () => setLastExecutedNotice(null),
    createMacro,
    updateMacro,
    deleteMacro,
    startRecording,
    stopRecording,
    appendRecordedInput,
    executeMacro,
  };
}
