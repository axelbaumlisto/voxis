import { useState, ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { SECTION_KEY_MAP } from "../../lib/settingsRegistry";

interface SectionProps {
  /** Display title; used as-is when no i18n key resolves. */
  title: string;
  /** Raw section string used to look up the i18n key (SECTION_KEY_MAP). */
  sectionKey?: string;
  /** Render a disclosure toggle (used by the collapsed Advanced section). */
  collapsible?: boolean;
  /** Initial open state when `collapsible` is true. */
  defaultOpen?: boolean;
  children: ReactNode;
}

function Section({
  title,
  sectionKey,
  collapsible = false,
  defaultOpen = true,
  children,
}: SectionProps) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(collapsible ? defaultOpen : true);
  const i18nKey = sectionKey ? SECTION_KEY_MAP[sectionKey] : undefined;
  const heading = i18nKey ? t(i18nKey) : title;
  return (
    <div className="settings-section">
      {collapsible ? (
        <h3 className="settings-section-title">
          <button
            type="button"
            className="settings-section-toggle"
            aria-expanded={open}
            data-testid={`settings-section-toggle-${sectionKey ?? title}`}
            onClick={() => setOpen((prev) => !prev)}
          >
            <span>{heading}</span>
            <span className="settings-section-toggle-icon" aria-hidden="true">
              {open ? "▾" : "▸"}
            </span>
          </button>
        </h3>
      ) : (
        <h3 className="settings-section-title">{heading}</h3>
      )}
      {open && <div className="settings-section-content">{children}</div>}
    </div>
  );
}

export default Section;
