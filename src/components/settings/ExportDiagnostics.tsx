/**
 * ExportDiagnostics — opt-in "Export Diagnostics" settings button.
 *
 * Triggers the local `export_diagnostics` Tauri command which copies the app's
 * logs/ and debug/ directories plus a REDACTED config summary into a fresh
 * folder under the config directory. 100% local, on-demand — no network call,
 * and secret values (api_key, LLM provider keys) are never included.
 *
 * The resulting absolute path is never rendered as raw text: the success
 * message is localized and the path lives in the tooltip (`title`), with
 * Copy and Reveal actions.
 */
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { open } from "@tauri-apps/plugin-shell";
import FieldWrapper from "./FieldWrapper";
import { exportDiagnostics } from "../../lib/commands";
import { describeError } from "../../lib/errors";

export interface ExportDiagnosticsProps {
  label: string;
  description?: string;
}

export default function ExportDiagnostics({
  label,
  description,
}: ExportDiagnosticsProps) {
  const { t } = useTranslation();
  const [busy, setBusy] = useState(false);
  const [path, setPath] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  const onExport = async () => {
    setBusy(true);
    setError(null);
    setPath(null);
    setCopied(false);
    try {
      const out = await exportDiagnostics();
      setPath(out);
    } catch (e) {
      setError(describeError(t, e).text);
    } finally {
      setBusy(false);
    }
  };

  const onCopy = () => {
    if (!path) return;
    void navigator.clipboard?.writeText(path);
    setCopied(true);
  };

  const onReveal = () => {
    if (!path) return;
    void Promise.resolve(open(path)).catch(() => {});
  };

  return (
    <FieldWrapper label={label} description={description}>
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <button
          type="button"
          data-testid="export-diagnostics-button"
          onClick={() => void onExport()}
          disabled={busy}
        >
          {busy
            ? t("settings.exporting")
            : t("settings.exportDiagnostics")}
        </button>
        {path && (
          <div
            data-testid="export-diagnostics-result"
            role="status"
            title={path}
            style={{
              padding: "8px 12px",
              border: "1px solid var(--border, #2a2a2a)",
              borderRadius: 4,
              fontSize: "0.85em",
              lineHeight: 1.4,
              display: "flex",
              flexDirection: "column",
              gap: 8,
            }}
          >
            <span>{t("settings.exportDiagnosticsSuccess")}</span>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              <button
                type="button"
                className="secondary"
                data-testid="export-diagnostics-copy"
                onClick={onCopy}
              >
                {copied ? t("common.copied") : t("common.copy")}
              </button>
              <button
                type="button"
                className="secondary"
                data-testid="export-diagnostics-reveal"
                onClick={onReveal}
              >
                {t("settings.revealInFolder")}
              </button>
            </div>
          </div>
        )}
        {error && (
          <div
            data-testid="export-diagnostics-error"
            role="alert"
            style={{ color: "var(--error)", fontSize: "0.85em" }}
          >
            {error}
          </div>
        )}
      </div>
    </FieldWrapper>
  );
}
