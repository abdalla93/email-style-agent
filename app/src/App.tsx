import { useEffect, useState } from "react";

import AnalysisScreen from "./AnalysisScreen";
import AnswerBankScreen from "./AnswerBankScreen";
import { FREE_MODEL_TEST_PROMPT, getFreeModelProfile, testFreeModel } from "./api";
import Diagnostics from "./Diagnostics";
import DraftScreen from "./DraftScreen";
import EmailTypesScreen from "./EmailTypesScreen";
import IndexScreen from "./IndexScreen";
import LessonsScreen from "./LessonsScreen";
import MailSources from "./MailSources";
import PilotReport from "./PilotReport";
import PromptEditor from "./PromptEditor";
import ProviderProfilesPanel from "./ProviderProfiles";
import RecipientsScreen from "./RecipientsScreen";
import RedactionReview from "./RedactionReview";
import ReplyScreen from "./ReplyScreen";
import SuggestionPicker from "./SuggestionPicker";
import { useProviderProfiles } from "./useProviderProfiles";
import type { FreeModelProfile, FreeModelTestOutcome, SetupSnapshot } from "./types";
import WorkspaceSetup from "./WorkspaceSetup";
import { WorkspaceStatus } from "./WorkspaceStatus";
import { tauriWorkspaceApi } from "./workspaceApi";
import "./App.css";

const UPCOMING_SECTIONS = ["Dashboard"];

function formatCost(costUsd: number): string {
  if (costUsd === 0) {
    return "$0.00";
  }
  return `$${costUsd.toFixed(4)}`;
}

function formatCount(value: number): string {
  return value.toLocaleString("en-US");
}

function TestResult({
  outcome,
  onSwitchToFallback,
  switchingToFallback,
}: {
  outcome: FreeModelTestOutcome;
  onSwitchToFallback?: () => void;
  switchingToFallback?: boolean;
}) {
  if (outcome.status === "success") {
    const { tokens } = outcome;
    return (
      <section
        className="card result-card result-success"
        aria-labelledby="result-title"
        data-testid="test-result"
      >
        <div className="result-heading">
          <span className="status-mark status-mark-success" aria-hidden="true" />
          <div>
            <p className="eyebrow">Connection check</p>
            <h2 id="result-title">Free model is working</h2>
          </div>
        </div>

        <div className="reply-block">
          <p className="field-label">Reply from the model</p>
          <p className="reply-text" dir="auto" data-testid="reply-text">
            {outcome.replyText}
          </p>
        </div>

        <dl className="metrics-grid">
          <div className="metric metric-cost">
            <dt>Cost</dt>
            <dd data-testid="cost">{formatCost(outcome.costUsd)}</dd>
          </div>
          <div className="metric">
            <dt>Input tokens</dt>
            <dd data-testid="tokens-input">{formatCount(tokens.input)}</dd>
          </div>
          <div className="metric">
            <dt>Output tokens</dt>
            <dd data-testid="tokens-output">{formatCount(tokens.output)}</dd>
          </div>
          <div className="metric">
            <dt>Reasoning tokens</dt>
            <dd data-testid="tokens-reasoning">{formatCount(tokens.reasoning)}</dd>
          </div>
          <div className="metric">
            <dt>Cache read</dt>
            <dd data-testid="tokens-cache-read">{formatCount(tokens.cacheRead)}</dd>
          </div>
          <div className="metric">
            <dt>Cache write</dt>
            <dd data-testid="tokens-cache-write">{formatCount(tokens.cacheWrite)}</dd>
          </div>
        </dl>

        <p className="result-meta">
          Model <code>{outcome.model}</code>
          <span aria-hidden="true"> · </span>
          Agent <code>{outcome.agent}</code>
          <span aria-hidden="true"> · </span>
          Writer-only
        </p>
      </section>
    );
  }

  return (
    <section
      className="card result-card result-failure"
      role="alert"
      aria-labelledby="result-title"
      data-testid="test-result"
      data-error-code={outcome.code}
    >
      <div className="result-heading">
        <span className="status-mark status-mark-failure" aria-hidden="true" />
        <div>
          <p className="eyebrow">Free model test failed</p>
          <h2 id="result-title">{outcome.title}</h2>
        </div>
      </div>
      <p className="failure-message">{outcome.message}</p>
      {outcome.hint ? (
        <div
          className={`hint-box${outcome.canSwitchToFallback ? " hint-box-fallback" : ""}`}
          data-testid="failure-hint"
        >
          <p className="field-label">
            {outcome.canSwitchToFallback ? "Switch to fallback" : "What to do next"}
          </p>
          <p>{outcome.hint}</p>
          {outcome.canSwitchToFallback && onSwitchToFallback ? (
            <button
              type="button"
              className="secondary-button hint-action"
              onClick={() => void onSwitchToFallback()}
              disabled={switchingToFallback}
            >
              {switchingToFallback ? "Switching…" : "Switch to NVIDIA NIM fallback"}
            </button>
          ) : null}
        </div>
      ) : null}
      {outcome.detail ? (
        <details className="failure-detail">
          <summary>Technical detail</summary>
          <pre dir="ltr">{outcome.detail}</pre>
        </details>
      ) : null}
    </section>
  );
}

function App() {
  const [profile, setProfile] = useState<FreeModelProfile | null>(null);
  const [profileError, setProfileError] = useState<string | null>(null);
  const [testing, setTesting] = useState(false);
  const [outcome, setOutcome] = useState<FreeModelTestOutcome | null>(null);
  const [requestError, setRequestError] = useState<string | null>(null);
  const providerProfiles = useProviderProfiles();
  const [workspace, setWorkspace] = useState<SetupSnapshot | null>(null);
  const [workspaceResolved, setWorkspaceResolved] = useState(false);
  const [workspaceLoadError, setWorkspaceLoadError] = useState(false);
  const [section, setSection] = useState<
    | "settings"
    | "sources"
    | "pilot"
    | "review"
    | "index"
    | "analysis"
    | "recipients"
    | "types"
    | "answerbank"
    | "lessons"
    | "draft"
    | "reply"
    | "diagnostics"
  >("settings");

  useEffect(() => {
    let active = true;
    getFreeModelProfile()
      .then((loaded) => {
        if (active) {
          setProfile(loaded);
        }
      })
      .catch((error: unknown) => {
        if (active) {
          setProfileError(error instanceof Error ? error.message : String(error));
        }
      });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    let active = true;
    tauriWorkspaceApi
      .getSnapshot()
      .then((loaded) => {
        if (active) {
          setWorkspace(loaded);
          setWorkspaceResolved(true);
        }
      })
      .catch(() => {
        if (active) {
          setWorkspaceLoadError(true);
          setWorkspaceResolved(true);
        }
      });
    return () => {
      active = false;
    };
  }, []);

  async function handleTestFreeModel() {
    setTesting(true);
    setOutcome(null);
    setRequestError(null);
    try {
      const result = await testFreeModel();
      setOutcome(result);
    } catch (error: unknown) {
      setRequestError(error instanceof Error ? error.message : String(error));
    } finally {
      setTesting(false);
    }
  }

  if (!workspaceResolved) {
    return (
      <div className="setup-loading" role="status" data-testid="workspace-loading">
        <span className="spinner" aria-hidden="true" />
        <p>Loading Workspace…</p>
      </div>
    );
  }

  if (workspace && !workspace.setupComplete) {
    return <WorkspaceSetup initialSnapshot={workspace} onOpenWorkspace={setWorkspace} />;
  }

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-mark" aria-hidden="true">
            E
          </div>
          <div>
            <p className="brand-name">Email Style Agent</p>
            <p className="brand-tagline">Your voice, on draft</p>
          </div>
        </div>

        <nav className="side-nav" aria-label="Sections">
          <p className="nav-label">Workspace</p>
          <ul>
            <li>
              <button
                type="button"
                className={`nav-item nav-button${
                  section === "sources" ? " nav-item-current" : ""
                }`}
                aria-current={section === "sources" ? "page" : undefined}
                onClick={() => setSection("sources")}
              >
                Mail sources
              </button>
            </li>
            <li>
              <button
                type="button"
                className={`nav-item nav-button${
                  section === "pilot" ? " nav-item-current" : ""
                }`}
                aria-current={section === "pilot" ? "page" : undefined}
                onClick={() => setSection("pilot")}
              >
                Pilot
              </button>
            </li>
            <li>
              <button
                type="button"
                className={`nav-item nav-button${
                  section === "review" ? " nav-item-current" : ""
                }`}
                aria-current={section === "review" ? "page" : undefined}
                onClick={() => setSection("review")}
              >
                Redaction review
              </button>
            </li>
            <li>
              <button
                type="button"
                className={`nav-item nav-button${
                  section === "index" ? " nav-item-current" : ""
                }`}
                aria-current={section === "index" ? "page" : undefined}
                onClick={() => setSection("index")}
              >
                Index
              </button>
            </li>
            <li>
              <button
                type="button"
                className={`nav-item nav-button${
                  section === "analysis" ? " nav-item-current" : ""
                }`}
                aria-current={section === "analysis" ? "page" : undefined}
                onClick={() => setSection("analysis")}
              >
                Analyze
              </button>
            </li>
            <li>
              <button
                type="button"
                className={`nav-item nav-button${
                  section === "recipients" ? " nav-item-current" : ""
                }`}
                aria-current={section === "recipients" ? "page" : undefined}
                onClick={() => setSection("recipients")}
              >
                Recipients
              </button>
            </li>
            <li>
              <button
                type="button"
                className={`nav-item nav-button${
                  section === "types" ? " nav-item-current" : ""
                }`}
                aria-current={section === "types" ? "page" : undefined}
                onClick={() => setSection("types")}
              >
                Email types
              </button>
            </li>
            <li>
              <button
                type="button"
                className={`nav-item nav-button${
                  section === "answerbank" ? " nav-item-current" : ""
                }`}
                aria-current={section === "answerbank" ? "page" : undefined}
                onClick={() => setSection("answerbank")}
              >
                Answer bank
              </button>
            </li>
            <li>
              <button
                type="button"
                className={`nav-item nav-button${
                  section === "lessons" ? " nav-item-current" : ""
                }`}
                aria-current={section === "lessons" ? "page" : undefined}
                onClick={() => setSection("lessons")}
              >
                Lessons
              </button>
            </li>
            <li>
              <button
                type="button"
                className={`nav-item nav-button${
                  section === "draft" ? " nav-item-current" : ""
                }`}
                aria-current={section === "draft" ? "page" : undefined}
                onClick={() => setSection("draft")}
              >
                Draft
              </button>
            </li>
            <li>
              <button
                type="button"
                className={`nav-item nav-button${
                  section === "reply" ? " nav-item-current" : ""
                }`}
                aria-current={section === "reply" ? "page" : undefined}
                onClick={() => setSection("reply")}
              >
                Reply
              </button>
            </li>
            <li>
              <button
                type="button"
                className={`nav-item nav-button${
                  section === "settings" ? " nav-item-current" : ""
                }`}
                aria-current={section === "settings" ? "page" : undefined}
                onClick={() => setSection("settings")}
              >
                Settings
              </button>
            </li>
            <li>
              <button
                type="button"
                className={`nav-item nav-button${
                  section === "diagnostics" ? " nav-item-current" : ""
                }`}
                aria-current={section === "diagnostics" ? "page" : undefined}
                onClick={() => setSection("diagnostics")}
              >
                Diagnostics
              </button>
            </li>
            {UPCOMING_SECTIONS.map((item) => (
              <li key={item}>
                <span className="nav-item nav-item-upcoming" aria-disabled="true">
                  {item}
                  <span className="nav-soon">Soon</span>
                </span>
              </li>
            ))}
          </ul>
        </nav>

        {workspace?.setupComplete ? <WorkspaceStatus snapshot={workspace} /> : null}

        <p className="sidebar-foot">
          Built on OpenCode (MIT) · not affiliated with the OpenCode team
        </p>
      </aside>

      <main className="content">
        {section === "sources" ? (
          workspace?.setupComplete ? (
            <MailSources />
          ) : (
            <section className="card sources-empty" data-testid="sources-workspace-required">
              <div className="sources-empty-copy">
                <h2>Mail sources</h2>
                <p>Finish Workspace setup before adding a mail source.</p>
              </div>
            </section>
          )
        ) : section === "pilot" ? (
          workspace?.setupComplete ? (
            <PilotReport />
          ) : (
            <section className="card sources-empty" data-testid="pilot-workspace-required">
              <div className="sources-empty-copy">
                <h2>Pilot redaction</h2>
                <p>Finish Workspace setup before running the pilot.</p>
              </div>
            </section>
          )
        ) : section === "review" ? (
          workspace?.setupComplete ? (
            <RedactionReview />
          ) : (
            <section className="card sources-empty" data-testid="review-workspace-required">
              <div className="sources-empty-copy">
                <h2>Redaction review</h2>
                <p>Finish Workspace setup before reviewing redaction.</p>
              </div>
            </section>
          )
        ) : section === "index" ? (
          workspace?.setupComplete ? (
            <IndexScreen />
          ) : (
            <section className="card sources-empty" data-testid="index-workspace-required">
              <div className="sources-empty-copy">
                <h2>Hybrid index</h2>
                <p>Finish Workspace setup before building the index.</p>
              </div>
            </section>
          )
        ) : section === "analysis" ? (
          workspace?.setupComplete ? (
            <AnalysisScreen />
          ) : (
            <section className="card sources-empty" data-testid="analysis-workspace-required">
              <div className="sources-empty-copy">
                <h2>Analyze</h2>
                <p>Finish Workspace setup before running analysis.</p>
              </div>
            </section>
          )
        ) : section === "recipients" ? (
          workspace?.setupComplete ? (
            <RecipientsScreen />
          ) : (
            <section className="card sources-empty" data-testid="recipients-workspace-required">
              <div className="sources-empty-copy">
                <h2>Recipients</h2>
                <p>Finish Workspace setup before working with recipient categories.</p>
              </div>
            </section>
          )
        ) : section === "types" ? (
          workspace?.setupComplete ? (
            <EmailTypesScreen />
          ) : (
            <section className="card sources-empty" data-testid="types-workspace-required">
              <div className="sources-empty-copy">
                <h2>Email types</h2>
                <p>Finish Workspace setup before analyzing email types.</p>
              </div>
            </section>
          )
        ) : section === "answerbank" ? (
          workspace?.setupComplete ? (
            <AnswerBankScreen />
          ) : (
            <section className="card sources-empty" data-testid="answer-bank-workspace-required">
              <div className="sources-empty-copy">
                <h2>Answer Bank</h2>
                <p>Finish Workspace setup before extracting the Answer Bank.</p>
              </div>
            </section>
          )
        ) : section === "lessons" ? (
          workspace?.setupComplete ? (
            <LessonsScreen />
          ) : (
            <section className="card sources-empty" data-testid="lessons-workspace-required">
              <div className="sources-empty-copy">
                <h2>Lessons</h2>
                <p>Finish Workspace setup before reviewing Lessons.</p>
              </div>
            </section>
          )
        ) : section === "draft" ? (
          workspace?.setupComplete ? (
            <DraftScreen
              renderSuggestions={(seam) => <SuggestionPicker seam={seam} />}
            />
          ) : (
            <section className="card sources-empty" data-testid="draft-workspace-required">
              <div className="sources-empty-copy">
                <h2>Draft</h2>
                <p>Finish Workspace setup before writing a Draft.</p>
              </div>
            </section>
          )
        ) : section === "reply" ? (
          workspace?.setupComplete ? (
            <ReplyScreen />
          ) : (
            <section className="card sources-empty" data-testid="reply-workspace-required">
              <div className="sources-empty-copy">
                <h2>Reply</h2>
                <p>Finish Workspace setup before using Reply.</p>
              </div>
            </section>
          )
        ) : section === "diagnostics" ? (
          <Diagnostics />
        ) : (
          <>
        {workspaceLoadError ? (
          <p className="workspace-unavailable" role="status" data-testid="workspace-unavailable">
            Workspace setup could not load. Settings are still available.
          </p>
        ) : null}
        <header className="page-header">
          <p className="eyebrow">Settings</p>
          <h1>Model provider</h1>
          <p className="page-lede">
            The free model writes plain text only. Email Style Agent builds every prompt, runs the
            deterministic pipeline, and never hands the model a tool.
          </p>
        </header>

        {profileError ? (
          <section className="card result-card result-failure" role="alert">
            <h2>Could not load the provider profile</h2>
            <p className="failure-message">{profileError}</p>
          </section>
        ) : null}

        <section className="card profile-card" aria-labelledby="provider-profile-title">
          <div className="profile-heading">
            <div>
              <div className="title-row">
                <h2 id="provider-profile-title">
                  {profile ? profile.displayName : "Loading provider profile…"}
                </h2>
                {profile?.isDefault ? <span className="badge badge-default">Default</span> : null}
                <span className="badge badge-free">Free</span>
              </div>
              {profile ? <p className="profile-summary">{profile.summary}</p> : null}
            </div>
          </div>

          {profile ? (
            <>
              <dl className="profile-facts">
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
                  <dt>Agent</dt>
                  <dd>
                    <code>{profile.agent}</code> · deny-all tools
                  </dd>
                </div>
                <div>
                  <dt>Price</dt>
                  <dd>{profile.priceNote}</dd>
                </div>
                <div>
                  <dt>Context</dt>
                  <dd>{profile.contextNote}</dd>
                </div>
              </dl>

              <div className="profile-actions">
                <button
                  type="button"
                  className="primary-button"
                  onClick={handleTestFreeModel}
                  disabled={testing}
                  aria-busy={testing}
                >
                  {testing ? (
                    <>
                      <span className="spinner" aria-hidden="true" />
                      Testing free model…
                    </>
                  ) : (
                    "Test free model"
                  )}
                </button>
                <p className="action-note">
                  Runs the OpenCode CLI with the writer-only agent and sends one prompt:{" "}
                  <code>{FREE_MODEL_TEST_PROMPT}</code>
                </p>
              </div>
            </>
          ) : null}
        </section>

        <ProviderProfilesPanel state={providerProfiles} />

        {outcome ? (
          <TestResult
            outcome={outcome}
            onSwitchToFallback={() => providerProfiles.activate("nvidia-nim")}
            switchingToFallback={providerProfiles.activatingId === "nvidia-nim"}
          />
        ) : null}

        {requestError ? (
          <section
            className="card result-card result-failure"
            role="alert"
            data-testid="test-result"
            data-error-code="invocation_failed"
          >
            <h2>Free model test could not run</h2>
            <p className="failure-message">{requestError}</p>
          </section>
        ) : null}


        {workspace?.setupComplete ? <PromptEditor /> : null}
          </>
        )}
      </main>
    </div>
  );
}

export default App;
