/**
 * UpdateNotice — opt-in "Check for updates" settings button.
 *
 * Triggers the manual-trigger `check_for_update` Tauri command, which fetches
 * the latest published GitHub release and compares it against the running app's
 * version. There is NO automatic background polling — the network call happens
 * only when the user clicks this button, keeping in line with the project's
 * "no telemetry" positioning.
 *
 * States: idle / checking / up-to-date / update available / error. Errors are
 * localized and deliberately neutral (no network-blaming raw detail).
 */
import { useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { useTranslation } from "react-i18next";
import packageJson from "../../../package.json";
import FieldWrapper from "./FieldWrapper";
import { checkForUpdate, type UpdateCheckResult } from "../../lib/commands";

export interface UpdateNoticeProps {
  label: string;
  description?: string;
}

export default function UpdateNotice({ label, description }: UpdateNoticeProps) {
  const { t } = useTranslation();
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<UpdateCheckResult | null>(null);
  const [error, setError] = useState(false);
  const [version, setVersion] = useState<string | null>(
    typeof packageJson.version === "string" ? packageJson.version : null
  );

  useEffect(() => {
    let alive = true;
    getVersion()
      .then((v) => {
        if (alive && typeof v === "string" && v.length > 0) setVersion(v);
      })
      .catch(() => {
        // Non-Tauri/test environments may not implement plugin:app|version.
      });
    return () => {
      alive = false;
    };
  }, []);

  const onCheck = async () => {
    setBusy(true);
    setError(false);
    setResult(null);
    try {
      const out = await checkForUpdate();
      setResult(out);
      if (out?.current_version) setVersion(out.current_version);
    } catch {
      setError(true);
    } finally {
      setBusy(false);
    }
  };

  return (
    <FieldWrapper label={label} description={description}>
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        {version && (
          <div data-testid="app-version" className="settings-field-description">
            {t("settings.versionLabel", { version })}
          </div>
        )}
        <button
          type="button"
          data-testid="check-for-update-button"
          onClick={() => void onCheck()}
          disabled={busy}
        >
          {busy ? t("settings.updateChecking") : t("settings.checkForUpdate")}
        </button>
        {result && (
          <div
            data-testid="check-for-update-result"
            role="status"
            style={{
              padding: "8px 12px",
              border: "1px solid var(--border, #2a2a2a)",
              borderRadius: 4,
              fontSize: "0.85em",
              lineHeight: 1.4,
              wordBreak: "break-word",
            }}
          >
            {result.update_available ? (
              <>
                {t("settings.updateAvailable", {
                  version: result.latest_version,
                })}{" "}
                <a
                  href={result.release_url}
                  target="_blank"
                  rel="noreferrer noopener"
                >
                  {t("settings.updateDownload")}
                </a>
              </>
            ) : (
              t("settings.updateUpToDate", { version: result.current_version })
            )}
          </div>
        )}
        {error && (
          <div
            data-testid="check-for-update-error"
            role="alert"
            style={{ color: "var(--error)", fontSize: "0.85em" }}
          >
            {t("settings.updateCheckFailed")}
          </div>
        )}
      </div>
    </FieldWrapper>
  );
}
