// src/theme-engine/ThemeHost.tsx
/**
 * ThemeHost — thin React host for code themes.
 * SRP: load module → mount into a div → push state → unmount on change.
 * DIP: module fetching and cancel action are injected via props.
 * Error policy: any load/mount failure → fallbackModule (never blank overlay).
 */
import { useEffect, useMemo, useRef } from "react";
import {
  THEME_API_VERSION,
  type ThemeApi,
  type ThemeInstance,
  type ThemeModule,
  type ThemeState,
} from "./contract";

export interface ThemeHostProps {
  themeId: string;
  state: ThemeState;
  /** Resolve themeId → module (Tauri readThemeScript + loader in production). */
  fetchModule: (themeId: string) => Promise<ThemeModule>;
  /** Statically-imported safe default theme. */
  fallbackModule: ThemeModule;
  onCancel: () => void;
  width?: number;
  height?: number;
  /** Manifest params for the active theme (free-form JSON). */
  params?: unknown;
}

type Listener = (s: ThemeState) => void;

type ActiveMode = Exclude<ThemeState["mode"], "idle">;

const STATE_LABELS: Record<ActiveMode, string> = {
  recording: "Recording",
  transcribing: "Transcribing…",
  error: "Error",
};

const STATE_ICONS: Record<ActiveMode, string> = {
  recording: "●",
  transcribing: "…",
  error: "!",
};

// One shared surface for every theme (DRY): canvas/GL themes only encode state
// via color/motion, so the host adds a readable text + icon + color badge while
// active. The reduced-motion query also disables the overlay chrome's CSS
// animations/transitions (grips/frame live outside ThemeHost in overlay.html).
const HOST_CSS = `
[data-testid="theme-host"] {
  position: relative;
}
[data-testid="theme-host"] .theme-host-content {
  width: 100%;
  height: 100%;
}
.overlay-state-surface {
  position: absolute;
  top: 4px;
  left: 50%;
  transform: translateX(-50%);
  z-index: 10;
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 2px 7px;
  border-radius: 999px;
  border: 1px solid rgba(255, 255, 255, 0.35);
  background: rgba(10, 10, 14, 0.72);
  color: #ffffff;
  font: 600 11px/1.2 -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
  white-space: nowrap;
  pointer-events: none;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.45);
  text-shadow: 0 1px 1px rgba(0, 0, 0, 0.5);
}
.overlay-state-surface .overlay-state-icon {
  font-size: 10px;
  line-height: 1;
}
.overlay-state-surface[data-mode="recording"] {
  border-color: #ff5c6c;
}
.overlay-state-surface[data-mode="recording"] .overlay-state-icon {
  color: #ff5c6c;
  animation: overlay-state-pulse 1200ms ease-in-out infinite;
}
.overlay-state-surface[data-mode="transcribing"] {
  border-color: #ffd166;
}
.overlay-state-surface[data-mode="transcribing"] .overlay-state-icon {
  color: #ffd166;
}
.overlay-state-surface[data-mode="error"] {
  border-color: #ff6b6b;
}
.overlay-state-surface[data-mode="error"] .overlay-state-icon {
  color: #ff6b6b;
}
@keyframes overlay-state-pulse {
  0%, 100% { opacity: 0.55; }
  50% { opacity: 1; }
}
@media (prefers-reduced-motion: reduce) {
  [data-testid="theme-host"],
  [data-testid="theme-host"] *,
  .drag-grip,
  .resize-grip,
  .resize-frame {
    animation: none !important;
    transition: none !important;
  }
}
`;

export default function ThemeHost({
  themeId,
  state,
  fetchModule,
  fallbackModule,
  onCancel,
  width = 172,
  height = 36,
  params,
}: ThemeHostProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const listenersRef = useRef<Set<Listener>>(new Set());
  const stateRef = useRef<ThemeState>(state);
  const instanceRef = useRef<ThemeInstance | null>(null);

  // Stabilize params by VALUE, not identity. The overlay loads the manifest
  // async and passes a fresh object/null on each render (setParams(null) then
  // setParams(obj)); without this the mount effect below would remount the
  // theme 2–3× on every show — a visible blink that also resets accumulated
  // motion state (wander/growth/deform). Keying on the serialized value means
  // we only remount when params actually change.
  const paramsKey = useMemo(() => {
    try {
      return JSON.stringify(params ?? null);
    } catch {
      return String(params);
    }
  }, [params]);

  // Push state to mounted theme (no remount).
  stateRef.current = state;
  useEffect(() => {
    for (const cb of listenersRef.current) {
      try {
        cb(state);
      } catch (err) {
        console.error("[ThemeHost] theme onState callback threw:", err);
      }
    }
  }, [state]);

  // (Re)mount on themeId change.
  useEffect(() => {
    let cancelled = false;
    const listeners = listenersRef.current;

    const mountModule = (mod: ThemeModule) => {
      const container = containerRef.current;
      if (!container || cancelled) return;
      container.innerHTML = "";
      const api: ThemeApi = {
        apiVersion: THEME_API_VERSION,
        params: params ?? null,
        size: { width, height },
        onState(cb) {
          listeners.add(cb);
          try {
            cb(stateRef.current);
          } catch (err) {
            console.error("[ThemeHost] initial onState push threw:", err);
          }
          return () => listeners.delete(cb);
        },
        actions: { cancel: onCancel },
      };
      instanceRef.current = mod.mount(container, api);
    };

    void (async () => {
      try {
        const mod = await fetchModule(themeId);
        mountModule(mod);
      } catch (err) {
        console.error(`[ThemeHost] theme '${themeId}' failed, using fallback:`, err);
        try {
          mountModule(fallbackModule);
        } catch (err2) {
          console.error("[ThemeHost] fallback theme failed too:", err2);
        }
      }
    })();

    return () => {
      cancelled = true;
      listeners.clear();
      try {
        instanceRef.current?.unmount();
      } catch (err) {
        console.error("[ThemeHost] unmount threw:", err);
      }
      instanceRef.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [themeId, paramsKey, width, height]);

  const mode = state.mode;
  return (
    <div
      style={{ width, height }}
      data-testid="theme-host"
      data-mode={mode}
    >
      <style>{HOST_CSS}</style>
      <div ref={containerRef} className="theme-host-content" />
      {mode !== "idle" && (
        <div
          className="overlay-state-surface"
          data-testid="overlay-state-surface"
          data-mode={mode}
          role="status"
          aria-live="polite"
        >
          <span className="overlay-state-icon" aria-hidden="true">
            {STATE_ICONS[mode]}
          </span>
          <span className="overlay-state-label">{STATE_LABELS[mode]}</span>
        </div>
      )}
    </div>
  );
}
