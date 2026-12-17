import { useEffect, useState } from "react";

import AnalysisScreen from "./AnalysisScreen";
import AnswerBankScreen from "./AnswerBankScreen";
import { FREE_MODEL_TEST_PROMPT, getFreeModelProfile, testFreeModel } from "./api";
import DetailsDisclosure from "./DetailsDisclosure";
import Diagnostics from "./Diagnostics";
import DraftScreen from "./DraftScreen";
import EmailTypesScreen from "./EmailTypesScreen";
import GetStarted from "./GetStarted";
import IndexScreen from "./IndexScreen";
import LessonsScreen from "./LessonsScreen";
import MailSources from "./MailSources";
import { DEFAULT_SECTION, NAV_GROUPS } from "./navigation";
import type { AppSection } from "./navigation";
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

function WorkspaceRequired({
  title,
  note,
  testId,
}: {
  title: string;
  note: string;
  testId: string;
}) {
  return (
    <section className="card sources-empty" data-testid={testId}>
      <div className="sources-empty-copy">
        <h2>{title}</h2>
        <p>{note}</p>
      </div>
    </section>
  );
}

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

        <DetailsDisclosure
          summary="Technical details"
          testId="free-test-details"
          className="result-details"
        >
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
        </DetailsDisclosure>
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
        <DetailsDisclosure
          summary="Technical detail"
          testId="free-test-failure-detail"
          className="failure-detail"
        >
          <pre dir="ltr">{outcome.detail}</pre>
        </DetailsDisclosure>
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
  const [section, setSection] = useState<AppSection>(DEFAULT_SECTION);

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
        <p>Loading your folder…</p>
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
          {NAV_GROUPS.map((group) => {
            const labelId = group.label ? `nav-group-${group.id}-label` : undefined;
            return (
            <div className="nav-group" key={group.id}>
              {group.label ? (
                <p className="nav-label" id={labelId}>
                  {group.label}
                </p>
              ) : null}
              <ul aria-labelledby={labelId}>
                {group.items.map((item) => (
                  <li key={item.section}>
                    <button
                      type="button"
                      className={`nav-item nav-button${
                        section === item.section ? " nav-item-current" : ""
                      }`}
                      aria-current={section === item.section ? "page" : undefined}
                      onClick={() => setSection(item.section)}
                    >
                      {item.label}
                    </button>
                  </li>
                ))}
              </ul>
            </div>
            );
          })}
        </nav>

        {workspace?.setupComplete ? <WorkspaceStatus snapshot={workspace} /> : null}

        <p className="sidebar-foot">
          Built on OpenCode (MIT) · not affiliated with the OpenCode team
        </p>
      </aside>

      <main className="content">
        {section === "getstarted" ? (
          workspace?.setupComplete ? (
            <GetStarted onNavigate={setSection} />
          ) : (
            <WorkspaceRequired
              title="Get started"
              note="Finish setting up your folder first."
              testId="getstarted-workspace-required"
            />
          )
        ) : section === "sources" ? (
          workspace?.setupComplete ? (
            <MailSources />
          ) : (
            <WorkspaceRequired
              title="Your mail"
              note="Finish setting up your folder before adding mail."
              testId="sources-workspace-required"
            />
          )
        ) : section === "pilot" ? (
          workspace?.setupComplete ? (
            <PilotReport />
          ) : (
            <WorkspaceRequired
              title="Try a few emails"
              note="Finish setting up your folder before trying a few emails."
              testId="pilot-workspace-required"
            />
          )
        ) : section === "review" ? (
          workspace?.setupComplete ? (
            <RedactionReview />
          ) : (
            <WorkspaceRequired
              title="Check what's hidden"
              note="Finish setting up your folder before checking what's hidden."
              testId="review-workspace-required"
            />
          )
        ) : section === "index" ? (
          workspace?.setupComplete ? (
            <IndexScreen />
          ) : (
            <WorkspaceRequired
              title="Search"
              note="Finish setting up your folder before setting up search."
              testId="index-workspace-required"
            />
          )
        ) : section === "analysis" ? (
          workspace?.setupComplete ? (
            <AnalysisScreen />
          ) : (
            <WorkspaceRequired
              title="Writing style"
              note="Finish setting up your folder before learning your writing style."
              testId="analysis-workspace-required"
            />
          )
        ) : section === "recipients" ? (
          workspace?.setupComplete ? (
            <RecipientsScreen />
          ) : (
            <WorkspaceRequired
              title="People you email"
              note="Finish setting up your folder before adding people you email."
              testId="recipients-workspace-required"
            />
          )
        ) : section === "types" ? (
          workspace?.setupComplete ? (
            <EmailTypesScreen />
          ) : (
            <WorkspaceRequired
              title="Email types"
              note="Finish setting up your folder before sorting your email types."
              testId="types-workspace-required"
            />
          )
        ) : section === "answerbank" ? (
          workspace?.setupComplete ? (
            <AnswerBankScreen />
          ) : (
            <WorkspaceRequired
              title="Saved answers"
              note="Finish setting up your folder before reviewing saved answers."
              testId="answer-bank-workspace-required"
            />
          )
        ) : section === "lessons" ? (
          workspace?.setupComplete ? (
            <LessonsScreen />
          ) : (
            <WorkspaceRequired
              title="What I've learned"
              note="Finish setting up your folder before reviewing what you've learned."
              testId="lessons-workspace-required"
            />
          )
        ) : section === "draft" ? (
          workspace?.setupComplete ? (
            <DraftScreen
              renderSuggestions={(seam) => <SuggestionPicker seam={seam} />}
            />
          ) : (
            <WorkspaceRequired
              title="Write an email"
              note="Finish setting up your folder before writing an email."
              testId="draft-workspace-required"
            />
          )
        ) : section === "reply" ? (
          workspace?.setupComplete ? (
            <ReplyScreen />
          ) : (
            <WorkspaceRequired
              title="Reply to an email"
              note="Finish setting up your folder before replying to an email."
              testId="reply-workspace-required"
            />
          )
        ) : section === "diagnostics" ? (
          <Diagnostics />
        ) : section === "aiinstructions" ? (
          workspace?.setupComplete ? (
            <PromptEditor />
          ) : (
            <WorkspaceRequired
              title="AI instructions"
              note="Finish setting up your folder before editing AI instructions."
              testId="aiinstructions-workspace-required"
            />
          )
        ) : (
          <>
        {workspaceLoadError ? (
          <p className="workspace-unavailable" role="status" data-testid="workspace-unavailable">
            We couldn't load your folder. Settings are still available.
          </p>
        ) : null}
        <header className="page-header">
          <p className="eyebrow">Settings</p>
          <h1>AI service</h1>
          <p className="page-lede">
            Choose the AI service that writes your emails. The free built-in service works out of
            the box, and NVIDIA NIM is available as a fallback if the free service is unavailable.
          </p>
        </header>

        {profileError ? (
          <section className="card result-card result-failure" role="alert">
            <h2>Could not load the AI service</h2>
            <p className="failure-message">{profileError}</p>
          </section>
        ) : null}

        <section className="card profile-card" aria-labelledby="provider-profile-title">
          <div className="profile-heading">
            <div>
              <div className="title-row">
                <h2 id="provider-profile-title">
                  {profile ? profile.displayName : "Loading AI service…"}
                </h2>
                {profile?.isDefault ? <span className="badge badge-default">Default</span> : null}
                <span className="badge badge-free">Free</span>
              </div>
              {profile ? <p className="profile-summary">{profile.summary}</p> : null}
            </div>
          </div>

          {profile ? (
            <>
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
                  Checks that the free AI service can write a short reply.
                </p>
              </div>

              <DetailsDisclosure
                summary="Show details"
                testId="free-model-details"
                className="profile-details"
              >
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

                <p className="action-note">
                  Runs the OpenCode CLI with the writer-only agent and sends one prompt:{" "}
                  <code>{FREE_MODEL_TEST_PROMPT}</code>
                </p>
              </DetailsDisclosure>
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
            <h2>Could not run the free model test</h2>
            <p className="failure-message">{requestError}</p>
          </section>
        ) : null}
          </>
        )}
      </main>
    </div>
  );
}

export default App;
