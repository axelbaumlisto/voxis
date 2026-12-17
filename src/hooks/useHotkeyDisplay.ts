import { useMemo, useState, useCallback, useEffect } from "react";
import { useTranslation } from "react-i18next";
import { getConfig } from "../lib/commands";
import { formatHotkeyForDisplay } from "../lib/status";
import { withRetry } from "../lib/retry";
import { DEFAULT_HOTKEY } from "../lib/constants";

/**
 * Hook for loading and displaying the configured hotkey.
 * SRP: Extracts hotkey loading logic from Layout.tsx.
 * DRY: Uses shared withRetry utility.
 *
 * @returns Object with hotkey string and reload function
 */
export function useHotkeyDisplay(): { hotkey: string; reload: () => void } {
  const { t } = useTranslation();
  const [hotkeyId, setHotkeyId] = useState(DEFAULT_HOTKEY);

  const reload = useCallback(async () => {
    try {
      const config = await withRetry(() => getConfig(), {
        maxRetries: 3,
        delay: 100,
      });
      setHotkeyId(config.hotkey);
    } catch {
      // Keep default hotkey on failure
    }
  }, []);

  useEffect(() => {
    reload();

    const handleConfigSaved = () => reload();
    window.addEventListener("config-saved", handleConfigSaved);
    return () => window.removeEventListener("config-saved", handleConfigSaved);
  }, [reload]);

  const hotkey = useMemo(
    () => formatHotkeyForDisplay(hotkeyId, t),
    [hotkeyId, t]
  );

  return { hotkey, reload };
}
