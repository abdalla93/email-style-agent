import { useCallback, useEffect, useState } from "react";

import { getPipelineBundle, runPipelineDiagnostics } from "./pipelineApi";
import type { PipelineBundleView, PipelineDiagnosticsOutcome } from "./types";

export interface PipelineDiagnosticsController {
  bundle: PipelineBundleView | null;
  bundleLoading: boolean;
  bundleError: string | null;
  running: boolean;
  outcome: PipelineDiagnosticsOutcome | null;
  requestError: string | null;
  runDiagnostics: () => Promise<void>;
}

export function usePipelineDiagnostics(): PipelineDiagnosticsController {
  const [bundle, setBundle] = useState<PipelineBundleView | null>(null);
  const [bundleLoading, setBundleLoading] = useState(true);
  const [bundleError, setBundleError] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const [outcome, setOutcome] = useState<PipelineDiagnosticsOutcome | null>(null);
  const [requestError, setRequestError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    getPipelineBundle()
      .then((loaded) => {
        if (active) {
          setBundle(loaded);
          setBundleError(null);
        }
      })
      .catch((err: unknown) => {
        if (active) {
          setBundleError(err instanceof Error ? err.message : String(err));
        }
      })
      .finally(() => {
        if (active) {
          setBundleLoading(false);
        }
      });
    return () => {
      active = false;
    };
  }, []);

  const runDiagnostics = useCallback(async (): Promise<void> => {
    setRunning(true);
    setRequestError(null);
    try {
      const result = await runPipelineDiagnostics();
      setOutcome(result);
    } catch (err: unknown) {
      setRequestError(err instanceof Error ? err.message : String(err));
    } finally {
      setRunning(false);
    }
  }, []);

  return {
    bundle,
    bundleLoading,
    bundleError,
    running,
    outcome,
    requestError,
    runDiagnostics,
  };
}
