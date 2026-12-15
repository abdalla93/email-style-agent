import { useEffect, useState } from "react";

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
      return "explicit always/never/from now on";
    case "repeated_pattern":
      return "same pattern 2+ times";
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
        <span className="lesson-badge lesson-badge-kind">{rule.kind}</span>
        <span className="lesson-badge">{rule.lang}</span>
      </div>
      <p
        className="lesson-provenance"
        data-testid={`lesson-rule-provenance-${rule.id}`}
      >
        Provenance: source edit <code>{provenance.editId || "—"}</code> ({provenance.mode || "draft"})
        · reason {reasonLabel(provenance.reason)} · {provenance.occurrences} occurrence(s) ·
        first seen {provenance.firstSeenAt || "—"} · updated {rule.updatedAt || "—"}
      </p>
      {provenance.editIds && provenance.editIds.length > 0 ? (
        <p className="lesson-muted">
          Edits: {provenance.editIds.map((id) => `edit ${id}`).join(", ")} · Lesson{" "}
          <code>{rule.id}</code>
        </p>
      ) : (
        <p className="lesson-muted">
          Lesson <code>{rule.id}</code>
        </p>
      )}
      {rule.supersedes && rule.supersedes.length > 0 ? (
        <p className="lesson-muted" data-testid={`lesson-rule-supersedes-${rule.id}`}>
          Superseded older conflicting Lesson(s): {rule.supersedes.join(", ")} — newer Lesson wins.
        </p>
      ) : null}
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
          <p>Loading Lessons…</p>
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
          <h2>Lessons screen could not load</h2>
          <p className="failure-message">{loadError ?? "The Lessons snapshot is unavailable."}</p>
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
        <p className="eyebrow">Stage 8 · Safe Zone only</p>
        <h1>Lessons</h1>
        <p className="page-lede">
          Lasting Lessons derived from Edit pairs in Draft and Reply mode. A Lesson is generalized
          only when you say always/never/from now on or the same pattern appears 2+ times;
          ambiguous first patterns ask you first. Newer Lessons win over conflicting older ones and
          every change snapshots <code>profile/history/</code> first and appends{" "}
          <code>profile/CHANGELOG.md</code>.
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
          <p className="lesson-muted">
            Snapshot: <code>{outcome.snapshotPath || "—"}</code> · Changelog:{" "}
            <code>{outcome.changelogPath}</code>
          </p>
        </section>
      ) : null}

      <section
        className="card lessons-section"
        aria-labelledby="lessons-pending-title"
        data-testid="lessons-pending"
      >
        <div className="lessons-section-head">
          <p className="eyebrow">Pending confirmation</p>
          <h2 id="lessons-pending-title">Should I remember these as a general preference?</h2>
          <p className="lesson-muted">
            Ambiguous first-time patterns are logged only until you accept them as a lasting Lesson
            or decline to keep them as log-only.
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
            No pending confirmation questions.
          </p>
        )}
      </section>

      <section
        className="card lessons-section"
        aria-labelledby="lessons-rules-title"
        data-testid="lessons-rules"
      >
        <div className="lessons-section-head">
          <p className="eyebrow">Current Lessons · provenance</p>
          <h2 id="lessons-rules-title">Active Lessons</h2>
          <p className="lesson-muted">
            {snapshot.counts.activeRules} active Lesson(s) · {snapshot.counts.pending} pending ·{" "}
            {snapshot.counts.logged} log entr{snapshot.counts.logged === 1 ? "y" : "ies"}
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
            <p>No lasting Lessons yet.</p>
            <p className="lesson-muted">
              Log-only edits and pending questions live in <code>{snapshot.paths.state}</code>;
              active Lessons appear here and in <code>{snapshot.paths.lessons}</code>.
            </p>
          </div>
        )}
      </section>

      <section
        className="card lessons-section"
        aria-labelledby="lessons-log-title"
        data-testid="lessons-log"
      >
        <div className="lessons-section-head">
          <p className="eyebrow">Log-only history</p>
          <h2 id="lessons-log-title">Lesson log</h2>
        </div>
        {snapshot.log.length === 0 ? (
          <p className="lesson-muted" data-testid="lessons-log-empty">
            No Lessons logged yet from Edit pairs.
          </p>
        ) : (
          <ul className="lesson-log-list">
            {[...snapshot.log]
              .reverse()
              .slice(0, 12)
              .map((entry, index) => (
                <li key={`${entry.at}-${entry.editId}-${index}`} data-testid={`lesson-log-${index}`}>
                  <span className="lesson-badge">{entry.outcome}</span>{" "}
                  <span dir="auto">{entry.proposedRule || entry.summary}</span>{" "}
                  <span className="lesson-muted">
                    at {entry.at || "—"} · edit <code>{entry.editId || "—"}</code>
                    {entry.reason ? ` · ${entry.reason}` : ""}
                  </span>
                </li>
              ))}
          </ul>
        )}
        <p className="lesson-muted">
          Files: <code>{snapshot.paths.lessons}</code> · <code>{snapshot.paths.state}</code> ·{" "}
          <code>{snapshot.paths.changelog}</code>
          {snapshot.updatedAt ? ` · updated ${snapshot.updatedAt}` : ""}
        </p>
      </section>
    </div>
  );
}
