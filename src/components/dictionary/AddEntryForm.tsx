import { useState, type RefObject } from "react";
import { useTranslation } from "react-i18next";

interface AddEntryFormProps {
  onAdd: (source: string, replacement: string) => Promise<void>;
  /** Optional ref to the source input (used by the empty-state Add affordance). */
  sourceInputRef?: RefObject<HTMLInputElement>;
}

function AddEntryForm({ onAdd, sourceInputRef }: AddEntryFormProps) {
  const { t } = useTranslation();
  const [source, setSource] = useState("");
  const [replacement, setReplacement] = useState("");
  const [adding, setAdding] = useState(false);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!source.trim() || !replacement.trim()) return;

    setAdding(true);
    try {
      await onAdd(source.trim(), replacement.trim());
      setSource("");
      setReplacement("");
    } catch {
      // Error is handled by the hook and displayed in parent
    } finally {
      setAdding(false);
    }
  };

  return (
    <form className="add-entry-form" onSubmit={handleSubmit}>
      <input
        ref={sourceInputRef}
        type="text"
        value={source}
        onChange={(e) => setSource(e.target.value)}
        placeholder={t("dictionary.sourcePlaceholder")}
        className="add-entry-input"
      />
      <span className="dictionary-arrow">→</span>
      <input
        type="text"
        value={replacement}
        onChange={(e) => setReplacement(e.target.value)}
        placeholder={t("dictionary.replacementPlaceholder")}
        className="add-entry-input"
      />
      <button
        type="submit"
        className="primary"
        disabled={adding || !source.trim() || !replacement.trim()}
      >
        {adding ? t("common.adding") : t("common.add")}
      </button>
    </form>
  );
}

export default AddEntryForm;
