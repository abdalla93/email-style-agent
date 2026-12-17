import { useState } from "react";

import { setActiveProfile } from "./api";

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

export interface ProviderSwitchButtonProps {
  target: "nvidia-nim" | "opencode-free";
  onSwitched?: () => void;
}

/**
 * One-click Provider profile switch offered from free-limit / NIM failures.
 * After a successful switch the caller can retry on the newly active profile.
 */
export default function ProviderSwitchButton({
  target,
  onSwitched,
}: ProviderSwitchButtonProps) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function handleClick() {
    setBusy(true);
    setError(null);
    try {
      await setActiveProfile(target);
      onSwitched?.();
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  const label =
    target === "nvidia-nim"
      ? "Switch to NVIDIA NIM fallback"
      : "Switch to free built-in AI service";

  return (
    <span className="provider-switch-action">
      <button
        type="button"
        className="secondary-button hint-action"
        data-testid={`provider-switch-${target}`}
        onClick={() => void handleClick()}
        disabled={busy}
        aria-busy={busy}
      >
        {busy ? "Switching..." : label}
      </button>
      {error ? (
        <span className="inline-error" role="alert" data-testid="provider-switch-error">
          {error}
        </span>
      ) : null}
    </span>
  );
}
