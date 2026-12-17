/**
 * OnboardingPage — first-run wizard (#10).
 *
 * 3 sequential steps in one stateful component:
 *   1. Mic probe       — real default-input capture probe + status/Continue anyway.
 *   2. Hotkey reminder — explains the configured hotkey + link to Settings.
 *   3. Finish setup    — honest next step (configure cloud/local in Settings).
 *
 * Gated by `commands.isFirstRun()` in App.tsx. Both "Done" and "Skip" (or Esc)
 * fire `commands.markFirstRunComplete()`; the setup checklist stays in
 * Settings/History until transcription is actually configured.
 *
 * KISS: no router sub-paths. The step index lives in local state. A
 * single render branch per step keeps the file compact.
 */
import { useCallback, useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { useTranslation } from "react-i18next";
import { commands } from "../bindings";
import { unwrapResult } from "../lib/commandResult";
import { describeError } from "../lib/errors";
import { useHotkeyDisplay } from "../hooks/useHotkeyDisplay";
import { isMac } from "../lib/platform";

type Step = 0 | 1 | 2;

// Step label keys — the `{i+1}.` number is interpolated separately, so only the
// label text is translated. Reused for the per-step heading ("Step N · <label>").
const STEP_LABEL_KEYS = [
  "onboarding.stepMicrophone",
  "onboarding.stepHotkey",
  "onboarding.stepTryIt",
] as const;

function StepNav({
  step,
  onSelect,
}: {
  step: Step;
  onSelect: (step: Step) => void;
}) {
  const { t } = useTranslation();
  return (
    <nav aria-label={t("onboarding.stepsAria")}>
      <ol className="onboarding-steps">
        {STEP_LABEL_KEYS.map((labelKey, i) => (
          <li key={labelKey}>
            <button
              type="button"
              className="onboarding-step-tab"
              data-testid={`onboarding-step-indicator-${i}`}
              aria-current={i === step ? "step" : undefined}
              onClick={() => onSelect(i as Step)}
            >
              {i + 1}. {t(labelKey)}
            </button>
          </li>
        ))}
      </ol>
    </nav>
  );
}

interface MicStatus {
  ok: boolean;
  text: string;
}

export default function OnboardingPage() {
  const { t } = useTranslation();
  const { hotkey } = useHotkeyDisplay();
  const [step, setStep] = useState<Step>(0);
  const [micStatus, setMicStatus] = useState<MicStatus | null>(null);
  const navigate = useNavigate();

  const onTestMic = async () => {
    try {
      // Real capture probe: opens the system default input device via cpal
      // and returns a typed error (shared no-device/permission copy).
      unwrapResult(await commands.onboardingProbeCapture());
      setMicStatus({ ok: true, text: t("onboarding.micGranted") });
    } catch (e) {
      setMicStatus({
        ok: false,
        text: t("onboarding.micFailed", {
          error: describeError(t, e).text,
        }),
      });
    }
  };

  const onDone = useCallback(async () => {
    try {
      unwrapResult(await commands.markFirstRunComplete());
      navigate("/");
    } catch (e) {
      console.error("markFirstRunComplete failed:", e);
      // Navigate anyway — the user shouldn't be trapped on the
      // onboarding page because of a one-time persistence glitch.
      navigate("/");
    }
  }, [navigate]);

  // Esc behaves like Skip/Close: finish onboarding without configuring.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        void onDone();
      }
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [onDone]);

  return (
    <div className="onboarding-page" data-testid="onboarding-page">
      <div className="onboarding-card">
        <div className="onboarding-header">
          <h1>{t("onboarding.welcome")}</h1>
          <button
            type="button"
            className="secondary onboarding-skip"
            data-testid="onboarding-skip"
            onClick={() => void onDone()}
          >
            {t("onboarding.skip")}
          </button>
        </div>

        <StepNav step={step} onSelect={setStep} />

        {step === 0 && (
          <section className="onboarding-step" data-testid="onboarding-step-mic">
            <h2>
              {t("onboarding.stepHeading", {
                number: 1,
                label: t("onboarding.stepMicrophone"),
              })}
            </h2>
            <p>
              {isMac()
                ? t("onboarding.micBody")
                : t("onboarding.micBodyNonMac")}
            </p>
            <div className="onboarding-actions">
              <button
                type="button"
                className="secondary"
                data-testid="onboarding-test-mic"
                onClick={() => void onTestMic()}
              >
                {t("onboarding.testMicrophone")}
              </button>
            </div>
            {micStatus && (
              <p
                data-testid="onboarding-mic-status"
                className={
                  micStatus.ok ? "onboarding-status" : "onboarding-error"
                }
                role={micStatus.ok ? "status" : "alert"}
              >
                {micStatus.text}
              </p>
            )}
            <div className="onboarding-actions">
              {micStatus && !micStatus.ok && (
                <button
                  type="button"
                  className="secondary"
                  data-testid="onboarding-continue-anyway"
                  onClick={() => setStep(1)}
                >
                  {t("onboarding.continueAnyway")}
                </button>
              )}
              <button
                type="button"
                className="primary"
                data-testid="onboarding-next-0"
                onClick={() => setStep(1)}
              >
                {t("onboarding.next")}
              </button>
            </div>
          </section>
        )}

        {step === 1 && (
          <section className="onboarding-step" data-testid="onboarding-step-hotkey">
            <h2>
              {t("onboarding.stepHeading", {
                number: 2,
                label: t("onboarding.stepHotkey"),
              })}
            </h2>
            <p>{t("onboarding.hotkeyBody", { hotkey })}</p>
            <p className="onboarding-hint">
              {t("onboarding.hotkeyBodySettings")}
            </p>
            <div className="onboarding-actions">
              <button
                type="button"
                className="secondary"
                data-testid="onboarding-back-1"
                onClick={() => setStep(0)}
              >
                {t("onboarding.back")}
              </button>
              <button
                type="button"
                className="primary"
                data-testid="onboarding-next-1"
                onClick={() => setStep(2)}
              >
                {t("onboarding.next")}
              </button>
            </div>
          </section>
        )}

        {step === 2 && (
          <section className="onboarding-step" data-testid="onboarding-step-try">
            <h2>
              {t("onboarding.stepHeading", {
                number: 3,
                label: t("onboarding.stepTryIt"),
              })}
            </h2>
            <p>{t("onboarding.tryBody", { hotkey })}</p>
            <p className="onboarding-hint">{t("onboarding.tryBodyLater")}</p>
            <div className="onboarding-actions">
              <button
                type="button"
                className="secondary"
                data-testid="onboarding-back-2"
                onClick={() => setStep(1)}
              >
                {t("onboarding.back")}
              </button>
              <button
                type="button"
                className="primary"
                data-testid="onboarding-done"
                onClick={() => void onDone()}
              >
                {t("onboarding.done")}
              </button>
            </div>
          </section>
        )}
      </div>
    </div>
  );
}
