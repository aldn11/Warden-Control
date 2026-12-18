import { useCallback, useEffect, useMemo, useState } from "react";
import { safeInvoke, safeListen } from "../lib/tauri";
import { BUILTIN_THEMES, TOKYO_NIGHT_THEME } from "./builtins";
import { applyThemeToDocument, type ThemeDefinition } from "./tokens";

const THEME_STORAGE_KEY = "warden-control.theme-preference";
const OMARCHY_THEME_CHANGED_EVENT = "omarchy-theme-changed";

export function useTheme() {
  const [selectedThemeId, setSelectedThemeId] = useState<string>(() => {
    try {
      return localStorage.getItem(THEME_STORAGE_KEY) ?? "omarchy";
    } catch {
      return "omarchy";
    }
  });
  const [omarchyTheme, setOmarchyTheme] = useState<ThemeDefinition | null>(
    null,
  );
  const [builtinThemes, setBuiltinThemes] =
    useState<ReadonlyArray<ThemeDefinition>>(BUILTIN_THEMES);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;

    void (async () => {
      const [remoteBuiltins, currentOmarchy] = await Promise.all([
        safeInvoke<ThemeDefinition[]>("list_builtin_themes"),
        safeInvoke<ThemeDefinition | null>("get_omarchy_theme"),
      ]);
      if (!active) {
        return;
      }
      if (remoteBuiltins && remoteBuiltins.length > 0) {
        setBuiltinThemes(remoteBuiltins);
      }
      setOmarchyTheme(currentOmarchy);

      unlisten = await safeListen<ThemeDefinition>(
        OMARCHY_THEME_CHANGED_EVENT,
        (updated) => {
          if (active) {
            setOmarchyTheme(updated);
          }
        },
      );
    })();

    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const activeTheme = useMemo<ThemeDefinition>(() => {
    if (selectedThemeId === "omarchy") {
      return omarchyTheme ?? TOKYO_NIGHT_THEME;
    }
    return (
      builtinThemes.find((t) => t.id === selectedThemeId) ?? TOKYO_NIGHT_THEME
    );
  }, [selectedThemeId, omarchyTheme, builtinThemes]);

  useEffect(() => {
    applyThemeToDocument(activeTheme);
  }, [activeTheme]);

  const selectTheme = useCallback((themeId: string) => {
    setSelectedThemeId(themeId);
    try {
      localStorage.setItem(THEME_STORAGE_KEY, themeId);
    } catch {
      // Ignore storage errors in restricted environments
    }
  }, []);

  return {
    activeTheme,
    selectedThemeId,
    omarchyAvailable: omarchyTheme !== null,
    builtinThemes,
    selectTheme,
  };
}
