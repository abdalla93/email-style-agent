import { useState } from "react";
import type { FormEvent, ReactNode } from "react";

import DetailsDisclosure from "./DetailsDisclosure";
import MaskedSecretInput from "./MaskedSecretInput";
import {
  FREE_MODEL_TEST_PROMPT,
  clearNimApiKey,
  saveNimApiKey,
  testNimModel,
} from "./api";
import type { ProviderProfilesController } from "./useProviderProfiles";
import type { NimTestOutcome, ProviderProfile } from "./types";

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

function formatCount(value: number): string {
  return value.toLocaleString("en-US");
}

function NimTestResult({
  outcome,
  onSwitchToFree,
  switchingToFree,
}: {
  outcome: NimTestOutcome;
  onSwitchToFree: () => void;
  switchingToFree: boolean;
}) {
  if (outcome.status === "success") {
    const { tokens } = outcome;
    return (
      <section
        className="card result-card result-success nim-result"
        aria-labelledby="nim-result-title"
        data-testid="nim-test-result"
      >
        <div className="result-heading">
          <span className="status-mark status-mark-success" aria-hidden="true" />
          <div>
            <p className="eyebrow">NIM connection check</p>
            <h2 id="nim-result-title">NIM fallback is working</h2>
          </div>
        </div>

        <div className="reply-block">
          <p className="field-label">Reply from the model</p>
          <p className="reply-text" dir="auto" data-testid="nim-reply-text">
            {outcome.replyText}
          </p>
        </div>

        <DetailsDisclosure
          summary="Technical details"
          testId="nim-test-details"
          className="result-details"
        >
          <dl className="metrics-grid metrics-grid-nim">
            <div className="metric">
              <dt>Input tokens</dt>
              <dd data-testid="nim-tokens-input">{formatCount(tokens.input)}</dd>
            </div>
            <div className="metric">
              <dt>Output tokens</dt>
              <dd data-testid="nim-tokens-output">{formatCount(tokens.output)}</dd>
            </div>
            <div className="metric metric-cost">
              <dt>Cost</dt>
              <dd data-testid="nim-cost-note">{outcome.costNote}</dd>
            </div>
          </dl>

          <p className="result-meta">
            Model <code>{outcome.model}</code>
            <span aria-hidden="true"> · </span>
            Endpoint <code>{outcome.endpoint}</code>
            <span aria-hidden="true"> · </span>
            Writer-only
          </p>
        </DetailsDisclosure>
      </section>
    );
  }

  return (
    <section
      className="card result-card result-failure nim-result"
      role="alert"
      aria-labelledby="nim-result-title"
      data-testid="nim-test-result"
      data-error-code={outcome.code}
    >
      <div className="result-heading">
        <span className="status-mark status-mark-failure" aria-hidden="true" />
        <div>
          <p className="eyebrow">NIM fallback test failed</p>
          <h2 id="nim-result-title">{outcome.title}</h2>
        </div>
      </div>
      <p className="failure-message">{outcome.message}</p>
      {outcome.hint ? (
        <div
          className={`hint-box${outcome.canSwitchToFree ? " hint-box-fallback" : ""}`}
          data-testid="nim-failure-hint"
        >
          <p className="field-label">
            {outcome.canSwitchToFree ? "Switch AI service" : "What to do next"}
          </p>
          <p>{outcome.hint}</p>
          {outcome.canSwitchToFree ? (
            <button
              type="button"
              className="secondary-button hint-action"
              onClick={onSwitchToFree}
              disabled={switchingToFree}
            >
              {switchingToFree ? "Switching…" : "Switch to built-in free service"}
            </button>
          ) : null}
        </div>
      ) : null}
      {outcome.detail ? (
        <DetailsDisclosure
          summary="Technical detail"
          testId="nim-failure-detail"
          className="failure-detail"
        >
          <pre dir="ltr">{outcome.detail}</pre>
        </DetailsDisclosure>
      ) : null}
    </section>
  );
}

function ProfileOption({
  profile,
  active,
  activating,
  onActivate,
  extraDetails,
  children,
}: {
  profile: ProviderProfile;
  active: boolean;
  activating: boolean;
  onActivate: () => void;
  extraDetails?: ReactNode;
  children?: ReactNode;
}) {
  const switchLabel =
    profile.id === "opencode-free" ? "Use built-in free service" : "Use NVIDIA NIM fallback";
  return (
    <li
      className={`provider-profile-option${active ? " provider-profile-option-active" : ""}`}
      data-testid={`profile-${profile.id}`}
      data-active={active ? "true" : "false"}
    >
      <div className="provider-profile-top">
        <div className="title-row">
          <h3>{profile.displayName}</h3>
          {profile.isDefault ? (
            <span className="badge badge-default-profile">Free built-in</span>
          ) : null}
          {profile.isFallback ? <span className="badge badge-fallback">Fallback</span> : null}
          {active ? (
            <span className="badge badge-active" data-testid={`active-badge-${profile.id}`}>
              In use
            </span>
          ) : (
            <span className="badge badge-idle">Not in use</span>
          )}
        </div>
        <p className="profile-summary">{profile.summary}</p>

        {!active ? (
          <div className="provider-profile-actions">
            <button
              type="button"
              className="secondary-button"
              onClick={onActivate}
              disabled={activating}
              aria-busy={activating}
            >
              {activating ? "Switching…" : switchLabel}
            </button>
          </div>
        ) : null}

        <DetailsDisclosure
          summary="Show details"
          testId={`profile-details-${profile.id}`}
        >
          <dl className="profile-facts profile-facts-compact">
            <div>
              <dt>Provider</dt>
              <dd>{profile.provider}</dd>
            </div>
            <div>
              <dt>Model</dt>
              <dd>
                <code>{profile.model}</code>
              </dd>
            </div>
            <div>
              <dt>Runtime</dt>
              <dd>{profile.runtime}</dd>
            </div>
            <div>
              <dt>Price</dt>
              <dd>{profile.priceNote}</dd>
            </div>
          </dl>
          {extraDetails}
        </DetailsDisclosure>
      </div>
      {children}
    </li>
  );
}

export default function ProviderProfilesPanel({
  state,
}: {
  state: ProviderProfilesController;
}) {
  const { view, loading, error, activatingId, activate, setNimKeySaved } = state;

  const [keyFormOpen, setKeyFormOpen] = useState(false);
  const [keyInput, setKeyInput] = useState("");
  const [keyBusy, setKeyBusy] = useState(false);
  const [keyError, setKeyError] = useState<string | null>(null);
  const [keyNotice, setKeyNotice] = useState<string | null>(null);

  const [testing, setTesting] = useState(false);
  const [outcome, setOutcome] = useState<NimTestOutcome | null>(null);
  const [requestError, setRequestError] = useState<string | null>(null);

  if (!view) {
    return (
      <section
        className="card provider-profiles-card"
        aria-labelledby="provider-profiles-title"
        data-testid="provider-profiles"
      >
        <div className="profile-heading">
          <div>
            <p className="eyebrow">AI service</p>
            <h2 id="provider-profiles-title">AI service options</h2>
          </div>
        </div>
        <p className="profile-summary" data-testid="provider-profiles-loading">
          {loading
            ? "Loading AI service…"
            : `AI service options are unavailable${error ? `: ${error}` : "."}`}
        </p>
      </section>
    );
  }

  const keySaved = view.nimKeySaved;

  async function handleSaveKey(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (keyBusy) {
      return;
    }
    setKeyBusy(true);
    setKeyError(null);
    setKeyNotice(null);
    try {
      const status = await saveNimApiKey(keyInput);
      setNimKeySaved(status.saved);
      setKeyFormOpen(false);
      setKeyNotice(
        status.saved
          ? `Key saved in ${status.storage}. It will not be shown again.`
          : "The key was not saved.",
      );
    } catch (err: unknown) {
      setKeyError(errorMessage(err));
    } finally {
      // Never leave the pasted key sitting in the field after an attempt.
      setKeyInput("");
      setKeyBusy(false);
    }
  }

  async function handleClearKey() {
    if (keyBusy) {
      return;
    }
    setKeyBusy(true);
    setKeyError(null);
    setKeyNotice(null);
    try {
      const status = await clearNimApiKey();
      setNimKeySaved(status.saved);
      setKeyNotice(`Saved key removed from ${status.storage}.`);
    } catch (err: unknown) {
      setKeyError(errorMessage(err));
    } finally {
      setKeyBusy(false);
    }
  }

  async function handleTestNim() {
    setTesting(true);
    setOutcome(null);
    setRequestError(null);
    try {
      const result = await testNimModel();
      setOutcome(result);
    } catch (err: unknown) {
      setRequestError(errorMessage(err));
    } finally {
      setTesting(false);
    }
  }

  return (
    <section
      className="card provider-profiles-card"
      aria-labelledby="provider-profiles-title"
      data-testid="provider-profiles"
    >
      <div className="profile-heading">
        <div>
          <p className="eyebrow">AI service</p>
          <h2 id="provider-profiles-title">Choose your AI service</h2>
          <p className="profile-summary">
            Pick the AI service that writes your emails. The built-in free service is used by
            default, and NVIDIA NIM is available as a fallback. Your choice is saved in the app
            settings.
          </p>
        </div>
      </div>

      {error ? (
        <p className="inline-error" role="status" data-testid="provider-profiles-error">
          {error}
        </p>
      ) : null}

      <ul className="provider-profile-list">
        {view.profiles.map((profile) => {
          const active = profile.id === view.activeProfileId;
          return (
            <ProfileOption
              key={profile.id}
              profile={profile}
              active={active}
              activating={activatingId === profile.id}
              onActivate={() => {
                void activate(profile.id);
              }}
              extraDetails={
                profile.id === "nvidia-nim" ? (
                  <p className="action-note">
                    Calls NVIDIA NIM directly over HTTPS with the writer-only prompt{" "}
                    <code>{FREE_MODEL_TEST_PROMPT}</code>.
                  </p>
                ) : undefined
              }
            >
              {profile.id === "nvidia-nim" ? (
                <div className="nim-panel" data-testid="nim-panel">
                  <div className="nim-key-panel">
                    <div>
                      <p className="field-label">API key</p>
                      <p className="nim-key-status" data-testid="nim-key-status">
                        {keySaved
                          ? "API key saved in Windows Credential Manager. The key is never shown again."
                          : "No API key saved. Paste an nvapi- key to use the fallback."}
                      </p>
                    </div>

                    <div className="nim-key-actions">
                      {!keyFormOpen ? (
                        <>
                          <button
                            type="button"
                            className="secondary-button"
                            onClick={() => {
                              setKeyFormOpen(true);
                              setKeyError(null);
                              setKeyNotice(null);
                            }}
                            disabled={keyBusy}
                          >
                            {keySaved ? "Replace API key" : "Add API key"}
                          </button>
                          {keySaved ? (
                            <button
                              type="button"
                              className="ghost-button"
                              onClick={() => {
                                void handleClearKey();
                              }}
                              disabled={keyBusy}
                            >
                              Remove saved key
                            </button>
                          ) : null}
                        </>
                      ) : (
                        <form className="key-form" onSubmit={handleSaveKey}>
                          <label className="key-label" htmlFor="nim-api-key-input">
                            NVIDIA NIM API key
                          </label>
                          <MaskedSecretInput
                            id="nim-api-key-input"
                            data-testid="nim-api-key-input"
                            className="text-input"
                            name="nim-api-key"
                            autoComplete="off"
                            spellCheck={false}
                            placeholder="nvapi-…"
                            value={keyInput}
                            onChange={(event) => setKeyInput(event.target.value)}
                            disabled={keyBusy}
                            autoFocus
                          />
                          <div className="key-form-actions">
                            <button
                              type="submit"
                              className="secondary-button"
                              disabled={keyBusy}
                            >
                              {keyBusy ? "Saving key…" : "Save key"}
                            </button>
                            <button
                              type="button"
                              className="ghost-button"
                              onClick={() => {
                                setKeyFormOpen(false);
                                setKeyInput("");
                                setKeyError(null);
                              }}
                              disabled={keyBusy}
                            >
                              Cancel
                            </button>
                          </div>
                          <p className="key-storage-note">
                            Stored only in Windows Credential Manager. Never written to your folder
                            or settings files.
                          </p>
                        </form>
                      )}
                    </div>

                    {keyError ? (
                      <p className="inline-error" role="alert" data-testid="nim-key-error">
                        {keyError}
                      </p>
                    ) : null}
                    {keyNotice ? (
                      <p className="inline-notice" role="status" data-testid="nim-key-notice">
                        {keyNotice}
                      </p>
                    ) : null}
                  </div>

                  <div className="nim-test-panel">
                    <button
                      type="button"
                      className="primary-button"
                      onClick={() => {
                        void handleTestNim();
                      }}
                      disabled={testing}
                      aria-busy={testing}
                    >
                      {testing ? (
                        <>
                          <span className="spinner" aria-hidden="true" />
                          Testing NIM fallback…
                        </>
                      ) : (
                        "Test NIM fallback"
                      )}
                    </button>
                    <p className="action-note">
                      Checks that the NVIDIA NIM fallback can write a short reply.
                    </p>
                  </div>
                </div>
              ) : null}
            </ProfileOption>
          );
        })}
      </ul>

      {outcome ? (
        <NimTestResult
          outcome={outcome}
          onSwitchToFree={() => {
            void activate("opencode-free");
          }}
          switchingToFree={activatingId === "opencode-free"}
        />
      ) : null}

      {requestError ? (
        <section
          className="card result-card result-failure nim-result"
          role="alert"
          data-testid="nim-test-result"
          data-error-code="invocation_failed"
        >
          <h2>NIM fallback test could not run</h2>
          <p className="failure-message">{requestError}</p>
        </section>
      ) : null}
    </section>
  );
}
