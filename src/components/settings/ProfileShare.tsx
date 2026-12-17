/**
 * ProfileShare — "Export profile" settings card (Advanced & About).
 *
 * Export-only: seals the desktop's own `VoxisProfile` (provider/model/guard/
 * LLM/dictionary settings — never history/corrections/debug, see the Rust
 * module docs for the full exclusion list) under a passphrase and writes it
 * to a local file for transfer to another device. API keys travel encrypted;
 * nothing is ever sent to a third-party service.
 *
 * When the caller leaves the passphrase empty the backend generates one from
 * the embedded wordlist and returns it exactly once for display.
 */
import { useState } from "react";
import { useTranslation } from "react-i18next";
import FieldWrapper from "./FieldWrapper";
import { isWindows } from "../../lib/platform";
import { exportProfileFile } from "../../lib/commands";

export interface ProfileShareProps {
  label: string;
  description?: string;
}

export default function ProfileShare({ label, description }: ProfileShareProps) {
  const { t } = useTranslation();
  const [exportPath, setExportPath] = useState("");
  const [exportPassphrase, setExportPassphrase] = useState("");
  const [exportBusy, setExportBusy] = useState(false);
  const [exportError, setExportError] = useState<string | null>(null);
  const [exportSuccess, setExportSuccess] = useState(false);
  const [revealedPassphrase, setRevealedPassphrase] = useState<string | null>(null);

  const placeholder = isWindows()
    ? t("settings.profileExportPlaceholderWindows")
    : t("settings.profileExportPlaceholderUnix");

  const onExport = async () => {
    const trimmedPath = exportPath.trim();
    if (!trimmedPath) {
      setExportError(t("settings.profileExportPathRequired"));
      setExportSuccess(false);
      return;
    }
    setExportBusy(true);
    setExportError(null);
    setExportSuccess(false);
    setRevealedPassphrase(null);
    try {
      const result = await exportProfileFile(trimmedPath, exportPassphrase || null);
      setExportSuccess(true);
      if (result?.passphrase) {
        setRevealedPassphrase(result.passphrase);
      }
    } catch {
      setExportError(t("settings.profileExportError"));
    } finally {
      setExportBusy(false);
    }
  };

  const onCopyPassphrase = () => {
    if (revealedPassphrase) {
      void navigator.clipboard?.writeText(revealedPassphrase);
    }
  };

  return (
    <FieldWrapper label={label} description={description}>
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <label className="settings-field-label" htmlFor="profile-export-path">
          {t("settings.profileExportPathLabel")}
        </label>
        <input
          id="profile-export-path"
          type="text"
          className="settings-field-input"
          data-testid="profile-share-export-path"
          placeholder={placeholder}
          value={exportPath}
          onChange={(e) => {
            setExportPath(e.target.value);
            if (exportError) setExportError(null);
          }}
          onBlur={() => {
            if (!exportPath.trim()) {
              setExportError(t("settings.profileExportPathRequired"));
            }
          }}
          aria-invalid={Boolean(exportError)}
        />
        <label className="settings-field-label" htmlFor="profile-export-passphrase">
          {t("settings.profilePassphraseLabel")}
        </label>
        <input
          id="profile-export-passphrase"
          type="password"
          className="settings-field-input"
          data-testid="profile-share-export-passphrase"
          placeholder={t("settings.profilePassphrasePlaceholder")}
          value={exportPassphrase}
          onChange={(e) => setExportPassphrase(e.target.value)}
        />
        <button
          type="button"
          data-testid="profile-share-export-button"
          onClick={() => void onExport()}
          disabled={exportBusy}
        >
          {exportBusy
            ? t("settings.exporting")
            : t("settings.profileExportButton")}
        </button>
        {exportSuccess && (
          <div
            data-testid="profile-share-export-success"
            role="status"
            style={{ fontSize: "0.85em" }}
          >
            {t("settings.profileExportSuccess")}
          </div>
        )}
        {revealedPassphrase && (
          <div
            data-testid="profile-share-export-passphrase-reveal"
            role="status"
            style={{
              display: "flex",
              flexDirection: "column",
              gap: 4,
              padding: "8px 12px",
              border: "1px solid var(--border, #2a2a2a)",
              borderRadius: 4,
            }}
          >
            <code data-testid="profile-share-export-passphrase-value">
              {revealedPassphrase}
            </code>
            <button
              type="button"
              className="secondary"
              data-testid="profile-share-copy-passphrase"
              onClick={onCopyPassphrase}
            >
              {t("common.copy")}
            </button>
            <span style={{ fontSize: "0.85em", color: "var(--error)" }}>
              {t("settings.profilePassphraseWarning")}
            </span>
          </div>
        )}
        {exportError && (
          <div
            data-testid="profile-share-export-error"
            role="alert"
            style={{ color: "var(--error)" }}
          >
            {exportError}
          </div>
        )}
      </div>
    </FieldWrapper>
  );
}
