import { useState, useEffect, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { listAudioDevices, AudioDevice } from "../lib/commands";
import { SettingOption } from "../lib/settingsRegistry";
import { parseAppError, type AppErrorPayload } from "../lib/errors";

/**
 * Hook for loading and managing audio devices.
 * SRP: Extracts audio device loading logic from SettingsPage.
 */
export function useAudioDevices(currentDevice: string | undefined) {
  const { t } = useTranslation();
  const [devices, setDevices] = useState<AudioDevice[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<AppErrorPayload | null>(null);

  useEffect(() => {
    listAudioDevices()
      .then((devs) => setDevices(devs ?? []))
      .catch((err) => {
        console.error("Failed to load audio devices:", err);
        // Keep the structured payload so the UI can localize the same
        // `no_audio_device` copy as onboarding.
        setError(parseAppError(err));
        // Graceful fallback - show only "Default" option when permission denied
        setDevices([]);
      })
      .finally(() => setLoading(false));
  }, []);

  const options: SettingOption[] = useMemo(() => {
    const opts: SettingOption[] = [
      { label: t("settings.options.audioDeviceDefault"), value: "default" },
    ];

    for (const device of devices) {
      if (device.id !== "default") {
        opts.push({ label: device.name, value: device.id });
      }
    }

    // Add current device if not already in list (e.g., device was disconnected)
    if (currentDevice && currentDevice !== "default") {
      const exists = opts.some((opt) => opt.value === currentDevice);
      if (!exists) {
        opts.push({
          label: t("settings.options.audioDeviceCurrent", { device: currentDevice }),
          value: currentDevice,
        });
      }
    }

    return opts;
  }, [devices, currentDevice, t]);

  return { devices, options, loading, error };
}
