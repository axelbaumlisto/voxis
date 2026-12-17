import { useTranslation } from "react-i18next";
import type { ProviderFormMode } from "../../hooks/useProviderForm";
import InputField from "./InputField";
import SelectField from "./SelectField";
import TextAreaField from "./TextAreaField";

interface ProviderModelOption {
  id: string;
  name: string;
}

interface ProviderFormBaseProps {
  mode: ProviderFormMode;
  providerId?: string;
  name: string;
  apiUrl: string;
  modelsText: string;
  defaultModel: string;
  models: ProviderModelOption[];
  onNameChange: (value: string) => void;
  onApiUrlChange: (value: string) => void;
  onModelsTextChange: (value: string) => void;
  onDefaultModelChange: (value: string) => void;
}

/**
 * Shared provider form fields used by add/edit flows.
 */
function ProviderFormBase({
  mode,
  providerId,
  name,
  apiUrl,
  modelsText,
  defaultModel,
  models,
  onNameChange,
  onApiUrlChange,
  onModelsTextChange,
  onDefaultModelChange,
}: ProviderFormBaseProps) {
  const { t } = useTranslation();
  return (
    <>
      <InputField
        label={t("settings.providerName")}
        value={name}
        onChange={onNameChange}
        placeholder={t("settings.providerNamePlaceholder")}
      />

      {mode === "edit" && (
        <InputField
          label={t("settings.providerId")}
          value={providerId ?? ""}
          onChange={() => {}}
          readonly
        />
      )}

      <InputField
        label={t("settings.providerApiUrl")}
        value={apiUrl}
        onChange={onApiUrlChange}
        placeholder={t("settings.providerApiUrlPlaceholder")}
      />

      <TextAreaField
        label={t("settings.providerModels")}
        description={t("settings.providerModelsDesc")}
        value={modelsText}
        onChange={onModelsTextChange}
        placeholder={t("settings.providerModelsPlaceholder")}
        rows={4}
      />

      {models.length > 0 && (
        <SelectField
          label={t("settings.providerDefaultModel")}
          value={defaultModel || models[0]?.id}
          onChange={onDefaultModelChange}
          options={models.map((m) => ({ value: m.id, label: m.name }))}
        />
      )}
    </>
  );
}

export default ProviderFormBase;
