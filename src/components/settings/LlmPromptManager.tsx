/**
 * LlmPromptManager — compact prompt row + "Manage prompts…" modal for the
 * LLM post-processing card (Settings → Output).
 *
 * The inline row shows only the active prompt selector and a normal
 * "Manage prompts…" button (keeps the Output card compact). The modal owns
 * the full list/editor: pick active, inline-edit name + body, create, delete.
 *
 * All persistence goes through auto-generated `commands.*` from
 * `src/bindings.ts` (DIP: no direct Tauri invoke calls). The component
 * keeps its own in-memory copy of the list + active id and re-fetches
 * after each mutation so the UI stays consistent without complex
 * optimistic updates (KISS).
 *
 * Tests in __tests__/LlmPromptManager.test.tsx stub the bindings module
 * and verify the render contract + persistence calls.
 */
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { commands } from "../../bindings";
import type { LlmPrompt } from "../../bindings";
import { unwrapResult } from "../../lib/commandResult";

type LoadState = "idle" | "loading" | "error";

/**
 * English defaults seeded by the Rust registry
 * (`crates/voxis-core/src/llm/prompts/mod.rs::default_prompts`).
 * A builtin prompt whose stored name/body still equals its seed is shown in
 * the UI locale (`settings.llmBuiltinPrompts.<id>.name|body`); once the user
 * edits it, the stored text wins (never overwrite user content with a
 * translation, and never persist the translation on its own).
 */
const BUILTIN_PROMPT_DEFAULTS: Record<string, { name: string; body: string }> = {
  fix_grammar: {
    name: "Fix grammar",
    body: "Fix grammar and punctuation in transcribed speech. Return ONLY the corrected text, no commentary.",
  },
  email_tone: {
    name: "Email tone",
    body: "Rewrite the transcribed speech as a polite professional email body. Preserve the user's intent. Return ONLY the rewritten text.",
  },
  bullet_list: {
    name: "Bullet list",
    body: "Turn the transcribed speech into a concise bullet list (one '- ' per point). Preserve the order. Return ONLY the list.",
  },
  summarize: {
    name: "Summarize",
    body: "Summarize the transcribed speech in 1\u20133 sentences. Return ONLY the summary.",
  },
};

/** Localized display fields for a prompt row; stored values stay untouched. */
function displayPrompt(p: LlmPrompt, t: TFunction): { name: string; body: string } {
  const builtin = BUILTIN_PROMPT_DEFAULTS[p.id];
  if (!builtin) return { name: p.name, body: p.prompt };
  return {
    name:
      p.name === builtin.name
        ? t(`settings.llmBuiltinPrompts.${p.id}.name`)
        : p.name,
    body:
      p.prompt === builtin.body
        ? t(`settings.llmBuiltinPrompts.${p.id}.body`)
        : p.prompt,
  };
}

export interface LlmPromptManagerProps {
  /** When false the editor is rendered read-only — useful for previews. */
  editable?: boolean;
}

function genId(name: string): string {
  // Stable id derived from the user-visible name. Lowercase, ASCII-safe
  // letters/numbers/underscores. Random suffix avoids collisions.
  const base = name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "")
    .slice(0, 32);
  const suffix = Math.random().toString(36).slice(2, 7);
  return `${base || "prompt"}_${suffix}`;
}

export default function LlmPromptManager({
  editable = true,
}: LlmPromptManagerProps) {
  const { t } = useTranslation();
  const [prompts, setPrompts] = useState<LlmPrompt[]>([]);
  const [activeId, setActiveId] = useState<string | null>(null);
  const [state, setState] = useState<LoadState>("idle");
  const [error, setError] = useState<string | null>(null);
  const [managerOpen, setManagerOpen] = useState(false);
  const displayed = (p: LlmPrompt) => displayPrompt(p, t);
  const activePrompt = prompts.find((p) => p.id === activeId);
  const activeTitle = activePrompt
    ? displayed(activePrompt).name
    : t("settings.llmPromptLegacy");

  const refresh = useCallback(async () => {
    setState("loading");
    setError(null);
    try {
      // Defensive defaults: synthetic/test environments may resolve
      // these commands with undefined when the bindings layer is
      // partly mocked. Treat that as "empty list / no active" so the
      // render never crashes (KISS, no separate "undefined" branch).
      const list = (unwrapResult(await commands.listLlmPrompts()) ?? []) as LlmPrompt[];
      const active = (unwrapResult(await commands.getActiveLlmPromptId()) ?? null) as
        | string
        | null;
      setPrompts(list);
      setActiveId(active);
      setState("idle");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      setState("error");
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  // Modal Escape closes the manager; stop propagation so app-level Escape
  // shortcuts (close/hide window) do not fire while the modal is open.
  useEffect(() => {
    if (!managerOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        setManagerOpen(false);
      }
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [managerOpen]);

  const onSelectActive = async (id: string | null) => {
    try {
      unwrapResult(await commands.setActiveLlmPromptId(id));
      setActiveId(id);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  const onUpdate = async (id: string, name: string, prompt: string) => {
    try {
      unwrapResult(await commands.updateLlmPrompt(id, name, prompt));
      await refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  const onCreate = async () => {
    const name = t("settings.llmPromptDefaultName");
    const id = genId(name);
    try {
      unwrapResult(
        await commands.createLlmPrompt(
          id,
          name,
          t("settings.llmPromptDefaultBody"),
        ),
      );
      await refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  const onDelete = async (id: string) => {
    try {
      unwrapResult(await commands.deleteLlmPrompt(id));
      await refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  return (
    <div className="settings-field llm-prompt-manager" data-testid="llm-prompt-manager">
      <div className="llm-prompt-row">
        <label className="settings-field-label" htmlFor="llm-prompt-active">
          {t("settings.llmPromptLabel")}
        </label>
        <select
          id="llm-prompt-active"
          className="settings-field-input"
          data-testid="llm-prompt-active-select"
          value={activeId ?? ""}
          title={activeTitle}
          onChange={(e) => void onSelectActive(e.target.value || null)}
          disabled={!editable || state === "loading"}
        >
          <option value="">{t("settings.llmPromptLegacy")}</option>
          {prompts.map((p) => (
            <option key={p.id} value={p.id}>
              {displayed(p).name}
            </option>
          ))}
        </select>
        <span aria-hidden="true">·</span>
        <button
          type="button"
          className="secondary"
          data-testid="llm-prompt-manage"
          onClick={() => setManagerOpen(true)}
        >
          {t("settings.managePrompts")}
        </button>
      </div>

      {managerOpen && (
        <div
          className="modal-overlay"
          role="dialog"
          aria-modal="true"
          aria-labelledby="llm-prompt-manager-title"
          data-testid="llm-prompt-manager-modal"
        >
          <div className="modal-content">
            <div className="modal-header">
              <h2 id="llm-prompt-manager-title">
                {t("settings.llmPromptManagerTitle")}
              </h2>
              <button
                type="button"
                className="modal-close"
                data-testid="llm-prompt-manager-close"
                aria-label={t("common.close")}
                onClick={() => setManagerOpen(false)}
              >
                ×
              </button>
            </div>
            <div className="modal-body">
              <div className="llm-prompt-manager__toolbar">
                <label htmlFor="llm-prompt-active-modal">
                  {t("settings.llmPromptActiveLabel")}
                </label>
                <select
                  id="llm-prompt-active-modal"
                  className="settings-field-input"
                  value={activeId ?? ""}
                  title={activeTitle}
                  onChange={(e) => void onSelectActive(e.target.value || null)}
                  disabled={!editable || state === "loading"}
                >
                  <option value="">{t("settings.llmPromptLegacy")}</option>
                  {prompts.map((p) => (
                    <option key={p.id} value={p.id}>
                      {displayed(p).name}
                    </option>
                  ))}
                </select>
                {editable && (
                  <button
                    type="button"
                    className="secondary"
                    data-testid="llm-prompt-create"
                    onClick={() => void onCreate()}
                    disabled={state === "loading"}
                  >
                    {t("settings.llmPromptNew")}
                  </button>
                )}
              </div>

              {error && (
                <div role="alert" style={{ color: "var(--error)" }}>
                  {error}
                </div>
              )}

              <ul className="llm-prompt-manager__list">
                {prompts.map((p) => {
                  const shown = displayed(p);
                  return (
                  <li
                    key={p.id}
                    data-testid={`llm-prompt-row-${p.id}`}
                    className="llm-prompt-manager__row"
                  >
                    <div className="llm-prompt-manager__fields">
                      <input
                        type="text"
                        className="settings-field-input"
                        value={shown.name}
                        data-testid={`llm-prompt-name-${p.id}`}
                        aria-label={t("settings.llmPromptName")}
                        onChange={(e) => void onUpdate(p.id, e.target.value, p.prompt)}
                        disabled={!editable}
                      />
                      <textarea
                        rows={3}
                        className="settings-field-input settings-textarea"
                        value={shown.body}
                        data-testid={`llm-prompt-body-${p.id}`}
                        aria-label={t("settings.llmPromptBody")}
                        onChange={(e) => void onUpdate(p.id, p.name, e.target.value)}
                        disabled={!editable}
                      />
                    </div>
                    {editable && (
                      <button
                        type="button"
                        className="secondary"
                        data-testid={`llm-prompt-delete-${p.id}`}
                        onClick={() => void onDelete(p.id)}
                      >
                        {t("common.delete")}
                      </button>
                    )}
                  </li>
                  );
                })}
              </ul>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
