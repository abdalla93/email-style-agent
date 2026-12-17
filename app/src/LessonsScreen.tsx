import { useEffect, useState } from "react";

import DetailsDisclosure from "./DetailsDisclosure";
import RememberPreferencePrompt from "./RememberPreferencePrompt";
import { tauriLessonsApi } from "./lessonsApi";
import type { LessonsApi } from "./lessonsApi";
import type {
  LessonConfirmResultView,
  LessonRuleView,
  LessonsSnapshot,
  LessonsSnapshotOutcome,
} from "./types";
import "./lessons.css";

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

function reasonLabel(reason: string): string {
  switch (reason) {
    case "explicit_always_never_from_now_on":
      return "you said always, never, or from now on";
    case "repeated_pattern":
      return "same pattern seen 2+ times";
    case "user_confirmed":
      return "confirmed by you";
    default:
      return reason || "pattern";
  }
}

function RuleCard({ rule }: { rule: LessonRuleView }) {
  const provenance = rule.provenance;
  return (
    <article className="lesson-rule" data-testid={`lesson-rule-${rule.id}`}>
      <div className="lesson-rule-head">
        <p className="lesson-rule-text" dir="auto" data-testid={`lesson-rule-text-${rule.id}`}>
          {rule.text}
        </p>
      </div>
      <DetailsDisclosure summary="Show details" testId={`lesson-rule-details-${rule.id}`}>
        <p
          className="lesson-provenance"
          data-testid={`lesson-rule-provenance-${rule.id}`}
        >
          Based on: your changes <code>{provenance.editId || "—"}</code> (
          {provenance.mode || "draft"}) · reason {reasonLabel(provenance.reason)} ·{" "}
          {provenance.occurrences} time(s) · first seen {provenance.firstSeenAt || "—"} · updated{" "}
          {rule.updatedAt || "—"} · kind{" "}
          <span className="lesson-badge lesson-badge-kind">{rule.kind}</span> · language{" "}
          <span className="lesson-badge">{rule.lang}</span>
        </p>
        {provenance.editIds && provenance.editIds.length > 0 ? (
          <p className="lesson-muted">
            Changes: {provenance.editIds.map((id) => `change ${id}`).join(", ")} · Learned
            preference <code>{rule.id}</code>
          </p>
        ) : (
          <p className="lesson-muted">
            Learned preference <code>{rule.id}</code>
          </p>
        )}
        {rule.supersedes && rule.supersedes.length > 0 ? (
          <p className="lesson-muted" data-testid={`lesson-rule-supersedes-${rule.id}`}>
            Replaces older conflicting learned preference(s): {rule.supersedes.join(", ")} — the
            newer learned preference wins.
          </p>
        ) : null}
      </DetailsDisclosure>
    </article>
  );
}

export interface LessonsScreenProps {
  api?: LessonsApi;
}

export default function LessonsScreen({ api = tauriLessonsApi }: LessonsScreenProps) {
  const [snapshot, setSnapshot] = useState<LessonsSnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [reloadToken, setReloadToken] = useState(0);
  const [outcome, setOutcome] = useState<LessonConfirmResultView | null>(null);

  useEffect(() => {
    let active = true;
    setLoading(true);
    setLoadError(null);
    api
      .getSnapshot()
      .then((loaded: LessonsSnapshotOutcome) => {
        if (!active) {
          return;
        }
        if (loaded.status === "snapshot") {
          setSnapshot(loaded.snapshot);
        } else {
          setLoadError(
            `${loaded.title}: ${loaded.message}${loaded.hint ? ` ${loaded.hint}` : ""}`,
          );
        }
        setLoading(false);
      })
      .catch((error: unknown) => {
        if (active) {
          setLoadError(errorMessage(error));
          setLoading(false);
        }
      });
    return () => {
      active = false;
    };
  }, [api, reloadToken]);

  function handleResolved(result: LessonConfirmResultView, nextSnapshot: LessonsSnapshot | null) {
    setOutcome(result);
    if (nextSnapshot) {
      setSnapshot(nextSnapshot);
    }
  }

  if (loading) {
    return (
      <div className="lessons-screen" data-testid="lessons-screen">
        <div className="setup-loading" role="status" data-testid="lessons-loading">
          <span className="spinner" aria-hidden="true" />
          <p>Loading what I&apos;ve learned…</p>
        </div>
      </div>
    );
  }

  if (loadError || !snapshot) {
    return (
      <div className="lessons-screen" data-testid="lessons-screen">
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="lessons-load-error"
        >
          <h2>What I&apos;ve learned could not load</h2>
          <p className="failure-message">
            {loadError ?? "Learned preferences are unavailable right now."}
          </p>
          <div className="profile-actions">
            <button
              type="button"
              className="secondary-button"
              data-testid="lessons-retry"
              onClick={() => setReloadToken((value) => value + 1)}
            >
              Try again
            </button>
          </div>
        </section>
      </div>
    );
  }

  const hasRules = snapshot.rules.length > 0;
  const hasPending = snapshot.pending.length > 0;
  return (
    <div className="lessons-screen" data-testid="lessons-screen">
      <header className="page-header">
        <p className="eyebrow">Your writing</p>
        <h1>What I&apos;ve learned</h1>
        <p className="page-lede">
          Preferences learned from the changes you make in Write an email and Reply to an email. A
          learned preference is saved when you say always/never/from now on or the same pattern
          appears 2+ times; first-time patterns ask you first. Newer learned preferences win over
          older conflicting ones.
        </p>
      </header>

      {outcome ? (
        <section
          className="lessons-result"
          role="status"
          data-testid="lessons-result"
          data-outcome={outcome.outcome}
        >
          <p data-testid="lessons-result-summary">{outcome.summary}</p>
          <DetailsDisclosure summary="Technical details" testId="lessons-result-details">
            <p className="lesson-muted">
              Restore point: <code>{outcome.snapshotPath || "—"}</code> · Change log:{" "}
              <code>{outcome.changelogPath}</code>
            </p>
          </DetailsDisclosure>
        </section>
      ) : null}

      <section
        className="card lessons-section"
        aria-labelledby="lessons-pending-title"
        data-testid="lessons-pending"
      >
        <div className="lessons-section-head">
          <p className="eyebrow">Waiting for your answer</p>
          <h2 id="lessons-pending-title">Should I remember these as a general preference?</h2>
          <p className="lesson-muted">
            First-time patterns are only noted until you accept them as a learned preference or
            choose not to save them.
          </p>
        </div>
        {hasPending ? (
          <div className="lesson-prompts">
            {snapshot.pending.map((question) => (
              <RememberPreferencePrompt
                key={question.id}
                question={question}
                api={api}
                testIdPrefix={`lessons-question-${question.id}`}
                showResult={false}
                onResolved={handleResolved}
              />
            ))}
          </div>
        ) : (
          <p className="lesson-muted" data-testid="lessons-pending-empty">
            No questions waiting for you.
          </p>
        )}
      </section>

      <section
        className="card lessons-section"
        aria-labelledby="lessons-rules-title"
        data-testid="lessons-rules"
      >
        <div className="lessons-section-head">
          <p className="eyebrow">Preferences you saved</p>
          <h2 id="lessons-rules-title">Learned preferences</h2>
          <p className="lesson-muted">
            {snapshot.counts.activeRules} learned preference(s) · {snapshot.counts.pending}{" "}
            waiting · {snapshot.counts.logged} logged change(s)
          </p>
        </div>
        {hasRules ? (
          <div className="lesson-rules">
            {snapshot.rules.map((rule) => (
              <RuleCard key={rule.id} rule={rule} />
            ))}
          </div>
        ) : (
          <div className="lessons-empty" data-testid="lessons-empty">
            <p>No learned preferences yet.</p>
            <p className="lesson-muted">
              Changes you make are noted here; accepted learned preferences appear on this screen.
            </p>
            <DetailsDisclosure summary="Technical details" testId="lessons-empty-details">
              <p className="lesson-muted">
                Log-only edits and waiting questions live in <code>{snapshot.paths.state}</code>;
                learned preferences are stored in <code>{snapshot.paths.lessons}</code>.
              </p>
            </DetailsDisclosure>
          </div>
        )}
      </section>

      <section
        className="card lessons-section"
        aria-labelledby="lessons-log-title"
        data-testid="lessons-log"
      >
        <div className="lessons-section-head">
          <p className="eyebrow">History</p>
          <h2 id="lessons-log-title">Change history</h2>
        </div>
        {snapshot.log.length === 0 ? (
          <p className="lesson-muted" data-testid="lessons-log-empty">
            No edits logged yet.
          </p>
        ) : (
          <ul className="lesson-log-list">
            {[...snapshot.log]
              .reverse()
              .slice(0, 12)
              .map((entry, index) => (
                <li key={`${entry.at}-${entry.editId}-${index}`} data-testid={`lesson-log-${index}`}>
                  <span dir="auto">{entry.proposedRule || entry.summary}</span>
                  <DetailsDisclosure
                    summary="Technical details"
                    testId={`lesson-log-details-${index}`}
                  >
                    <span className="lesson-badge">{entry.outcome}</span> at {entry.at || "—"} ·
                    change <code>{entry.editId || "—"}</code>
                    {entry.reason ? ` · ${entry.reason}` : ""}
                  </DetailsDisclosure>
                </li>
              ))}
          </ul>
        )}
        <DetailsDisclosure summary="Technical details" testId="lessons-paths-details">
          <p className="lesson-muted">
            Files: <code>{snapshot.paths.lessons}</code> · <code>{snapshot.paths.state}</code> ·{" "}
            <code>{snapshot.paths.changelog}</code>
            {snapshot.updatedAt ? ` · updated ${snapshot.updatedAt}` : ""}
          </p>
        </DetailsDisclosure>
      </section>
    </div>
  );
}
