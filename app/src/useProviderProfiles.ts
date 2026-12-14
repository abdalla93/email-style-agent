import { useCallback, useEffect, useState } from "react";

import { getProviderProfiles, setActiveProfile } from "./api";
import type { ProviderProfilesView } from "./types";

export interface ProviderProfilesController {
  view: ProviderProfilesView | null;
  loading: boolean;
  error: string | null;
  activatingId: string | null;
  activate: (profileId: string) => Promise<boolean>;
  setNimKeySaved: (saved: boolean) => void;
}

export function useProviderProfiles(): ProviderProfilesController {
  const [view, setView] = useState<ProviderProfilesView | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [activatingId, setActivatingId] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    getProviderProfiles()
      .then((loaded) => {
        if (active) {
          setView(loaded);
          setError(null);
        }
      })
      .catch((err: unknown) => {
        if (active) {
          setError(err instanceof Error ? err.message : String(err));
        }
      })
      .finally(() => {
        if (active) {
          setLoading(false);
        }
      });
    return () => {
      active = false;
    };
  }, []);

  const activate = useCallback(async (profileId: string): Promise<boolean> => {
    setActivatingId(profileId);
    setError(null);
    try {
      const loaded = await setActiveProfile(profileId);
      setView(loaded);
      return true;
    } catch (err: unknown) {
      setError(err instanceof Error ? err.message : String(err));
      return false;
    } finally {
      setActivatingId(null);
    }
  }, []);

  const setNimKeySaved = useCallback((saved: boolean) => {
    setView((current) => (current ? { ...current, nimKeySaved: saved } : current));
  }, []);

  return { view, loading, error, activatingId, activate, setNimKeySaved };
}
