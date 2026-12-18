import { useCallback, useEffect, useState } from "react";
import {
  DEFAULT_HIGHLIGHT_RULES,
  type HighlightColor,
  type HighlightRule,
} from "./semanticHighlight";

const STORAGE_KEY = "warden-control.highlight-rules.v1";

function loadStoredRules(): HighlightRule[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return [...DEFAULT_HIGHLIGHT_RULES];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed) || parsed.length === 0) {
      return [...DEFAULT_HIGHLIGHT_RULES];
    }
    return parsed as HighlightRule[];
  } catch {
    return [...DEFAULT_HIGHLIGHT_RULES];
  }
}

export function useHighlightRules() {
  const [rules, setRules] = useState<HighlightRule[]>(loadStoredRules);

  useEffect(() => {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(rules));
    } catch {
      // Ignore storage quota errors
    }
  }, [rules]);

  const toggleRule = useCallback((id: string) => {
    setRules((prev) =>
      prev.map((rule) =>
        rule.id === id ? { ...rule, enabled: !rule.enabled } : rule,
      ),
    );
  }, []);

  const addCustomRule = useCallback(
    (input: {
      name: string;
      pattern: string;
      flags: string;
      color: HighlightColor;
      bold: boolean;
    }) => {
      const next: HighlightRule = {
        id: `custom-${crypto.randomUUID()}`,
        name: input.name.trim(),
        pattern: input.pattern,
        flags: input.flags || "g",
        color: input.color,
        bold: input.bold,
        enabled: true,
        builtin: false,
      };
      setRules((prev) => [...prev, next]);
    },
    [],
  );

  const deleteRule = useCallback((id: string) => {
    setRules((prev) => prev.filter((r) => r.id !== id));
  }, []);

  const resetDefaults = useCallback(() => {
    setRules([...DEFAULT_HIGHLIGHT_RULES]);
  }, []);

  return {
    rules,
    toggleRule,
    addCustomRule,
    deleteRule,
    resetDefaults,
  };
}
