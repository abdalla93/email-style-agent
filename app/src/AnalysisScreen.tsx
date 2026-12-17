import { useEffect, useState } from "react";

import DetailsDisclosure from "./DetailsDisclosure";
import { tauriAnalysisApi } from "./analysisApi";
import type { AnalysisApi } from "./analysisApi";
import type {
  AnalysisLanguageView,
  AnalysisOutcome,
  AnalysisSnapshot,
  StatsArabicHabits,
  StatsLanguageBucket,
  StatsPercentiles,
  StatsReport,
} from "./types";
import ProviderSwitchButton from "./ProviderSwitchButton";
import "./analysis.css";

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

function formatPercent(share: number): string {
  const percent = share * 100;
  const rounded = Math.round(percent * 10) / 10;
  return `${rounded}%`;
}

function formatNumber(value: number, digits = 0): string {
  if (!Number.isFinite(value)) {
    return "0";
  }
  return value.toLocaleString("en-US", {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  });
}

function languageName(language: string): string {
  switch (language) {
    case "en":
      return "English";
    case "ar":
      return "Arabic";
    case "mixed":
      return "Mixed";
    default:
      return language;
  }
}

function stateLabel(bucket: StatsLanguageBucket): string {
  if (bucket.thinState === "too_thin") {
    return "Not enough emails yet (under 40)";
  }
  if (bucket.thinState === "thin") {
    return "Limited data (under 150 emails)";
  }
  return "Enough emails (150 or more)";
}

function stateBadgeClass(bucket: StatsLanguageBucket): string {
  if (bucket.thinState === "too_thin") {
    return "analysis-badge analysis-badge-danger";
  }
  if (bucket.thinState === "thin") {
    return "analysis-badge analysis-badge-thin";
  }
  return "analysis-badge analysis-badge-on";
}

function orderedLanguages(stats: StatsReport): string[] {
  const preferred = ["en", "ar", "mixed"];
  const present = Object.keys(stats.languages);
  const ordered = preferred.filter((language) => present.includes(language));
  for (const language of present.sort()) {
    if (!ordered.includes(language)) {
      ordered.push(language);
    }
  }
  return ordered.filter((language) => {
    const bucket = stats.languages[language];
    if (language === "mixed" && bucket.emailCount === 0) {
      return false;
    }
    return true;
  });
}

function percentileLine(stats: StatsPercentiles): string {
  return `median ${formatNumber(stats.p50, 1)} · p10 ${formatNumber(stats.p10, 1)} – p90 ${formatNumber(stats.p90, 1)} · min ${formatNumber(stats.min, 1)} · max ${formatNumber(stats.max, 1)} · mean ${formatNumber(stats.mean, 1)}`;
}

function FrequencyList({
  entries,
  testId,
}: {
  entries: { text: string; count: number; share: number }[];
  testId: string;
}) {
  if (entries.length === 0) {
    return (
      <p className="action-note" data-testid={testId}>
        None detected.
      </p>
    );
  }
  return (
    <ul className="analysis-freq-list" data-testid={testId}>
      {entries.map((entry) => (
        <li key={entry.text}>
          <span dir="auto">{entry.text}</span>
          <span className="analysis-muted">
            {entry.count} · {formatPercent(entry.share)}
          </span>
        </li>
      ))}
    </ul>
  );
}

function PunctuationSummary({ bucket }: { bucket: StatsLanguageBucket }) {
  const entries: [string, string][] = [
    ["exclamation", "!"],
    ["comma", ","],
    ["arabicComma", "،"],
    ["question", "?"],
    ["arabicQuestion", "؟"],
    ["period", "."],
    ["ellipsis", "..."],
    ["semicolon", ";"],
    ["colon", ":"],
  ];
  return (
    <ul className="analysis-punctuation-list" data-testid={`stats-punctuation-${bucket.language}`}>
      {entries.map(([key, glyph]) => {
        const item = bucket.punctuation[key as keyof StatsLanguageBucket["punctuation"]];
        return (
          <li key={key}>
            <span>
              {glyph} <span className="analysis-muted">{key}</span>
            </span>
            <span className="analysis-muted">
              {item.count} · {formatNumber(item.perEmail, 2)}/email
            </span>
          </li>
        );
      })}
    </ul>
  );
}

function ArabicHabits({ habits }: { habits: StatsArabicHabits }) {
  const code = habits.codeSwitching;
  return (
    <section
      className="analysis-habits"
      data-testid="arabic-habits"
      aria-labelledby="arabic-habits-title"
    >
      <h3 id="arabic-habits-title">Arabic script habits</h3>
      <div className="analysis-habits-grid">
        <div className="analysis-habit" data-testid="habits-digits">
          <h4>Number style</h4>
          <p>
            Dominant: <strong>{habits.digits.dominant}</strong>
          </p>
          <p className="analysis-muted">
            Arabic-Indic {habits.digits.arabicIndic} · Persian {habits.digits.persian} · ASCII{" "}
            {habits.digits.ascii} · {formatPercent(habits.digits.shareEmailsWithDigits)} of emails
            contain digits
          </p>
        </div>

        <div className="analysis-habit" data-testid="habits-punctuation">
          <h4>Punctuation style</h4>
          <p>
            Comma: <strong>{habits.punctuation.commaStyle}</strong> · Question mark:{" "}
            <strong>{habits.punctuation.questionStyle}</strong>
          </p>
          <p className="analysis-muted">
            ، {habits.punctuation.arabicComma} vs , {habits.punctuation.asciiComma} · ؟{" "}
            {habits.punctuation.arabicQuestion} vs ? {habits.punctuation.asciiQuestion} · ؛{" "}
            {habits.punctuation.arabicSemicolon} vs ; {habits.punctuation.asciiSemicolon}
          </p>
        </div>

        <div className="analysis-habit" data-testid="habits-honorifics">
          <h4>Honorifics</h4>
          <p>
            {habits.honorifics.count} uses in {habits.honorifics.emails} email(s) (
            {formatPercent(habits.honorifics.share)})
          </p>
          {habits.honorifics.tokens.length > 0 ? (
            <ul className="analysis-inline-list">
              {habits.honorifics.tokens.map((token) => (
                <li key={token.text} dir="auto">
                  {token.text} <span className="analysis-muted">×{token.count}</span>
                </li>
              ))}
            </ul>
          ) : null}
        </div>

        <div className="analysis-habit" data-testid="habits-tashkeel">
          <h4>Tashkeel &amp; tatweel</h4>
          <p>
            Tashkeel marks: {habits.tashkeel.marks} in {habits.tashkeel.emails} email(s) (
            {formatPercent(habits.tashkeel.share)})
          </p>
          <p>
            Tatweel marks: {habits.tatweel.marks} in {habits.tatweel.emails} email(s) (
            {formatPercent(habits.tatweel.share)})
          </p>
        </div>

        <div className="analysis-habit" data-testid="habits-arabizi">
          <h4>Arabizi</h4>
          <p>
            {habits.arabizi.tokens} token(s) in {habits.arabizi.emails} email(s) (
            {formatPercent(habits.arabizi.share)})
          </p>
          {habits.arabizi.topTokens.length > 0 ? (
            <ul className="analysis-inline-list">
              {habits.arabizi.topTokens.map((token) => (
                <li key={token.token}>
                  <span dir="ltr">{token.token}</span>{" "}
                  <span className="analysis-muted">×{token.count}</span>
                </li>
              ))}
            </ul>
          ) : (
            <p className="action-note">No Arabizi tokens detected.</p>
          )}
        </div>

        <div className="analysis-habit" data-testid="habits-code-switching">
          <h4>Code-switching (English terms)</h4>
          <p>
            {code.emailsWithLatin} email(s) ({formatPercent(code.share)}) · {code.latinTokens}{" "}
            Latin token(s) · {formatNumber(code.avgPerEmail, 2)}/email
          </p>
          <p className="analysis-muted">
            Kinds: business {code.byKind.business} · technical {code.byKind.technical} ·
            abbreviations {code.byKind.abbreviations} · general {code.byKind.general}
          </p>
          <p className="analysis-muted">
            Latin script {code.latinScript.tokens} token(s) in {code.latinScript.emails} email(s) ·
            transliterated {code.transliterated.tokens} token(s) in {code.transliterated.emails}{" "}
            email(s) ({formatPercent(code.transliterated.share)})
          </p>
          {code.topTerms.length > 0 ? (
            <ul className="analysis-inline-list">
              {code.topTerms.map((term) => (
                <li key={`${term.kind}-${term.term}`}>
                  <span dir="ltr">{term.term}</span>{" "}
                  <span className="analysis-muted">
                    ({term.kind}) ×{term.count}
                  </span>
                </li>
              ))}
            </ul>
          ) : null}
          {code.transliterated.topTerms.length > 0 ? (
            <ul className="analysis-inline-list" data-testid="habits-transliterated">
              {code.transliterated.topTerms.map((term) => (
                <li key={term.term}>
                  <span dir="auto">{term.term}</span>{" "}
                  <span className="analysis-muted">
                    → {term.english} ×{term.count}
                  </span>
                </li>
              ))}
            </ul>
          ) : null}
        </div>
      </div>
    </section>
  );
}

function StatsLanguageCard({ bucket }: { bucket: StatsLanguageBucket }) {
  const language = bucket.language;
  const recency = bucket.recencyWeighted;
  return (
    <article className="card analysis-stats-card" data-testid={`stats-card-${language}`}>
      <div className="analysis-card-head">
        <div>
          <p className="eyebrow">Your email habits</p>
          <h2>{languageName(language)}</h2>
        </div>
        <span
          className={stateBadgeClass(bucket)}
          data-testid={`stats-state-${language}`}
        >
          {stateLabel(bucket)}
        </span>
      </div>

      <dl className="analysis-summary-grid">
        <div>
          <dt>Emails</dt>
          <dd data-testid={`stats-count-${language}`}>{bucket.emailCount}</dd>
        </div>
        <div>
          <dt>Date range</dt>
          <dd>
            {bucket.dateRange.from ?? "—"} → {bucket.dateRange.to ?? "—"}
          </dd>
        </div>
        <div>
          <dt>Words per email</dt>
          <dd data-testid={`stats-words-${language}`}>
            {percentileLine(bucket.length.wordCount)}
          </dd>
        </div>
        <div>
          <dt>Paragraphs</dt>
          <dd>{percentileLine(bucket.length.paragraphCount)}</dd>
        </div>
        <div>
          <dt>Questions asked</dt>
          <dd data-testid={`stats-question-rate-${language}`}>
            {formatPercent(bucket.questions.rate)} ({bucket.questions.emailsWithQuestion} emails ·{" "}
            {bucket.questions.questionMarks} question marks)
          </dd>
        </div>
        <div>
          <dt>Emoji</dt>
          <dd data-testid={`stats-emoji-${language}`}>
            {bucket.emoji.count} in {bucket.emoji.emails} email(s) (
            {formatPercent(bucket.emoji.share)})
          </dd>
        </div>
      </dl>

      {bucket.thin && bucket.notes.length > 0 ? (
        <section
          className={`analysis-warning ${bucket.tooThin ? "analysis-warning-danger" : ""}`}
          data-testid={`thin-warning-${language}`}
        >
          <p className="field-label">
            {bucket.tooThin
              ? "Not enough emails for a full writing style"
              : "Limited data"}
          </p>
          <ul className="analysis-warning-list">
            {bucket.notes.map((note) => (
              <li key={note}>{note}</li>
            ))}
          </ul>
        </section>
      ) : null}

      {bucket.noise.noisy ? (
        <section
          className="analysis-warning analysis-warning-soft"
          data-testid={`noise-warning-${language}`}
        >
          <p className="field-label">Short emails may skew these numbers</p>
          <p>
            {bucket.noise.shortEmails} of {bucket.emailCount} email(s) are under{" "}
            {bucket.noise.shortEmailThresholdWords} words. {bucket.noise.notes.join(" ")}
          </p>
        </section>
      ) : (
        <p className="action-note" data-testid={`noise-clean-${language}`}>
          Every email is at least {bucket.noise.shortEmailThresholdWords} words long.
        </p>
      )}

      <div className="analysis-two-col">
        <div className="analysis-subsection">
          <h3>Greetings</h3>
          <p className="action-note">
            {bucket.greetings.withGreeting} of {bucket.emailCount} emails (
            {formatPercent(bucket.greetings.share)}) include a greeting.
          </p>
          <FrequencyList
            entries={bucket.greetings.top}
            testId={`stats-greetings-${language}`}
          />
        </div>
        <div className="analysis-subsection">
          <h3>Sign-offs</h3>
          <p className="action-note">
            {bucket.signoffs.withSignoff} of {bucket.emailCount} emails (
            {formatPercent(bucket.signoffs.share)}) include a sign-off.
          </p>
          <FrequencyList entries={bucket.signoffs.top} testId={`stats-signoffs-${language}`} />
        </div>
      </div>

      <div className="analysis-two-col">
        <div className="analysis-subsection">
          <h3>Punctuation</h3>
          <PunctuationSummary bucket={bucket} />
        </div>
        <div className="analysis-subsection" data-testid={`stats-recency-${language}`}>
          <h3>Recent emails count more</h3>
          <p className="action-note">Emails from recent months weigh more than older ones.</p>
          <DetailsDisclosure summary="Technical details" testId={`stats-recency-details-${language}`}>
            <p className="action-note">
              Half-life {recency.halfLifeDays} days · weighted at {recency.now}
            </p>
          </DetailsDisclosure>
          <dl className="analysis-recency-grid">
            <div>
              <dt>Average words, recent first</dt>
              <dd>{formatNumber(recency.meanWords, 1)}</dd>
            </div>
            <div>
              <dt>Question rate, recent first</dt>
              <dd>{formatPercent(recency.questionRate)}</dd>
            </div>
            <div>
              <dt>Share from the last 12 months</dt>
              <dd>{formatPercent(recency.recent12MonthsShare)}</dd>
            </div>
            <div>
              <dt>Top greeting, recent first</dt>
              <dd dir="auto">{recency.topGreeting ?? "—"}</dd>
            </div>
            <div>
              <dt>Top sign-off, recent first</dt>
              <dd dir="auto">{recency.topSignoff ?? "—"}</dd>
            </div>
          </dl>
        </div>
      </div>

      {bucket.emoji.top.length > 0 ? (
        <p className="analysis-muted">
          Top emoji:{" "}
          {bucket.emoji.top.map((entry) => `${entry.emoji} ×${entry.count}`).join(" · ")}
        </p>
      ) : null}

      {bucket.arabicHabits ? <ArabicHabits habits={bucket.arabicHabits} /> : null}
    </article>
  );
}

function ProfileCard({ view }: { view: AnalysisLanguageView }) {
  const language = view.language;
  return (
    <article className="card analysis-profile-card" data-testid={`profile-card-${language}`}>
      <div className="analysis-card-head">
        <div>
          <p className="eyebrow">Writing style</p>
          <h2>
            {view.label} ({language})
          </h2>
        </div>
        <div className="analysis-badges">
          {view.provisional ? (
            <span
              className="analysis-badge analysis-badge-provisional"
              data-testid={`provisional-${language}`}
            >
              Provisional
            </span>
          ) : null}
          <span
            className={`analysis-badge ${
              view.profileBuilt
                ? "analysis-badge-on"
                : view.tooThin
                  ? "analysis-badge-danger"
                  : "analysis-badge-off"
            }`}
            data-testid={`profile-state-${language}`}
          >
            {view.profileBuilt
              ? "Writing style ready"
              : view.tooThin
                ? "No full writing style yet"
                : "Not built yet"}
          </span>
        </div>
      </div>

      {view.problem ? (
        <p className="analysis-inline-problem" role="alert" data-testid={`profile-problem-${language}`}>
          {view.problem}
        </p>
      ) : null}

      {view.tooThin ? (
        <section
          className="analysis-warning analysis-warning-danger"
          data-testid={`too-thin-${language}`}
        >
          <p className="field-label">Not enough emails for a full writing style</p>
          <p>{view.thinMessage}</p>
          {view.defaultsNote ? (
            <p data-testid={`defaults-note-${language}`}>{view.defaultsNote}</p>
          ) : null}
          {view.feedbackPath ? (
            <DetailsDisclosure
              summary="Technical details"
              testId={`feedback-path-details-${language}`}
            >
              <p className="action-note">
                Feedback path: <code>{view.feedbackPath}</code>
              </p>
            </DetailsDisclosure>
          ) : null}
        </section>
      ) : view.thin ? (
        <section className="analysis-warning" data-testid={`profile-thin-${language}`}>
          <p className="field-label">Limited data</p>
          <p>{view.thinMessage}</p>
        </section>
      ) : null}

      {view.profileBuilt && view.profileMarkdown ? (
        <>
          <p className="action-note">
            Based on {view.sampleCount ?? 0} sampled email(s).
          </p>
          <DetailsDisclosure summary="Show details" testId={`profile-details-${language}`}>
            <p className="action-note" data-testid={`profile-meta-${language}`}>
              <code>{view.profilePath}</code> · {view.sampleCount ?? 0} sampled emails · mode{" "}
              {view.mode ?? "full"}
              {view.generatedAt ? ` · generated ${view.generatedAt}` : ""}
            </p>
          </DetailsDisclosure>
          <pre
            className="analysis-profile-markdown"
            dir="auto"
            data-testid={`profile-markdown-${language}`}
          >
            {view.profileMarkdown}
          </pre>
        </>
      ) : !view.tooThin ? (
        <p className="action-note" data-testid={`profile-empty-${language}`}>
          No writing style yet. Run analysis to learn your {view.label} writing style.
        </p>
      ) : null}
    </article>
  );
}

export interface AnalysisScreenProps {
  api?: AnalysisApi;
}

export default function AnalysisScreen({ api = tauriAnalysisApi }: AnalysisScreenProps) {
  const [snapshot, setSnapshot] = useState<AnalysisSnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [reloadToken, setReloadToken] = useState(0);

  const [mode, setMode] = useState<"full" | "quick">("full");
  const [seedInput, setSeedInput] = useState("");
  const [running, setRunning] = useState(false);
  const [outcome, setOutcome] = useState<AnalysisOutcome | null>(null);
  const [requestError, setRequestError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    setLoading(true);
    setLoadError(null);
    api
      .getSnapshot()
      .then((loaded) => {
        if (active) {
          setSnapshot(loaded);
          setLoading(false);
        }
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

  async function handleRun() {
    setRunning(true);
    setOutcome(null);
    setRequestError(null);
    const parsedSeed = seedInput.trim() ? Number.parseInt(seedInput.trim(), 10) : null;
    const seed = parsedSeed !== null && Number.isFinite(parsedSeed) ? parsedSeed : null;
    try {
      const result = await api.runAnalysis(mode, seed);
      setOutcome(result);
      if (result.status === "analyzed") {
        setSnapshot(result.snapshot);
      }
    } catch (error: unknown) {
      setRequestError(errorMessage(error));
    } finally {
      setRunning(false);
    }
  }

  if (loading) {
    return (
      <div className="analysis-screen" data-testid="analysis-screen">
        <div className="setup-loading" role="status" data-testid="analysis-loading">
          <span className="spinner" aria-hidden="true" />
          <p>Loading writing style…</p>
        </div>
      </div>
    );
  }

  if (loadError || !snapshot) {
    return (
      <div className="analysis-screen" data-testid="analysis-screen">
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="analysis-load-error"
        >
          <h2>Writing style screen could not load</h2>
          <p className="failure-message">
            {loadError ?? "Your writing style is unavailable right now."}
          </p>
          <div className="profile-actions">
            <button
              type="button"
              className="secondary-button"
              onClick={() => setReloadToken((value) => value + 1)}
            >
              Try again
            </button>
          </div>
        </section>
      </div>
    );
  }

  const stats = snapshot.stats;
  const statsLanguages = stats ? orderedLanguages(stats) : [];
  const profileViews = ["en", "ar"]
    .map((language) => snapshot.languages[language])
    .filter((view): view is AnalysisLanguageView => Boolean(view));

  return (
    <div className="analysis-screen" data-testid="analysis-screen">
      <header className="page-header">
        <p className="eyebrow">Your writing</p>
        <h1>Writing style</h1>
        <p className="page-lede">
          Learn how you write in English and Arabic: greetings, length, tone, and habits. Your
          writing style is built from past emails with personal details hidden, and each language
          is learned separately.
        </p>
      </header>

      {snapshot.problem ? (
        <section className="card analysis-warning" role="alert" data-testid="analysis-problem">
          <p>{snapshot.problem}</p>
        </section>
      ) : null}

      <section className="card analysis-section" aria-labelledby="analysis-run-title">
        <div className="analysis-card-head">
          <div>
            <p className="eyebrow">Email stats + writing style</p>
            <h2 id="analysis-run-title">Run analysis</h2>
          </div>
          {snapshot.generatedAt ? (
            <span className="analysis-badge analysis-badge-off" data-testid="analysis-last-run">
              Last run {snapshot.mode ?? "full"}
            </span>
          ) : null}
        </div>
        <p className="action-note">
          Full analysis looks at about 150 past emails per language; Quick builds a provisional
          style from about 40 emails per language. With fewer than 150 emails a language is marked
          limited, and with fewer than 40 emails no full writing style is built — sensible defaults
          apply and the app learns mainly from your feedback.
        </p>
        <div className="analysis-form">
          <div className="analysis-field">
            <label htmlFor="analysis-mode">Analysis mode</label>
            <select
              id="analysis-mode"
              value={mode}
              onChange={(event) => setMode(event.target.value === "quick" ? "quick" : "full")}
            >
              <option value="full">Full analysis (~150 emails per language)</option>
              <option value="quick">Quick provisional (~40 emails per language)</option>
            </select>
          </div>
          <div className="analysis-field">
            <label htmlFor="analysis-seed">Sample seed (optional)</label>
            <input
              id="analysis-seed"
              type="number"
              value={seedInput}
              onChange={(event) => setSeedInput(event.target.value)}
              placeholder="Random"
            />
          </div>
        </div>
        <div className="profile-actions">
          <button
            type="button"
            className="primary-button"
            onClick={() => void handleRun()}
            disabled={running}
            aria-busy={running}
          >
            {running ? (
              <>
                <span className="spinner" aria-hidden="true" />
                Running analysis…
              </>
            ) : (
              "Run analysis"
            )}
          </button>
        </div>
        <DetailsDisclosure summary="Show details" testId="analysis-run-details">
          <p className="action-note">
            Stats path: <code>{snapshot.statsPath}</code>
            {snapshot.generatedAt
              ? ` · last run mode ${snapshot.mode ?? "full"} · seed ${snapshot.seed ?? "—"} · sampled reproducibly`
              : ""}
          </p>
        </DetailsDisclosure>

        {requestError ? (
          <section
            className="card result-card result-failure"
            role="alert"
            data-testid="analysis-request-error"
          >
            <h2>Analysis could not run</h2>
            <p className="failure-message">{requestError}</p>
          </section>
        ) : null}

        {outcome?.status === "failure" ? (
          <section
            className="card result-card result-failure"
            role="alert"
            data-testid="analysis-error"
            data-error-code={outcome.code}
          >
            <div className="result-heading">
              <span className="status-mark status-mark-failure" aria-hidden="true" />
              <div>
                <p className="eyebrow">Writing style failed</p>
                <h2>{outcome.title}</h2>
              </div>
            </div>
            <p className="failure-message">{outcome.message}</p>
            <div
              className={`hint-box${
                outcome.canSwitchToFallback || outcome.canSwitchToFree
                  ? " hint-box-fallback"
                  : ""
              }`}
              data-testid="analysis-error-hint"
            >
              <p className="field-label">
                {outcome.canSwitchToFallback || outcome.canSwitchToFree
                  ? "Switch AI service"
                  : "What to do next"}
              </p>
              <p>{outcome.hint}</p>
              {outcome.canSwitchToFallback ? (
                <ProviderSwitchButton
                  target="nvidia-nim"
                  onSwitched={() => setOutcome(null)}
                />
              ) : null}
              {outcome.canSwitchToFree ? (
                <ProviderSwitchButton
                  target="opencode-free"
                  onSwitched={() => setOutcome(null)}
                />
              ) : null}
            </div>
          </section>
        ) : null}

        {outcome?.status === "analyzed" ? (
          <section
            className="card analysis-result-banner"
            role="status"
            data-testid="analysis-result"
          >
            <h3>Writing style updated</h3>
            <p className="action-note">Your email stats and writing styles are ready.</p>
            <DetailsDisclosure summary="Technical details" testId="analysis-result-details">
              <p className="action-note">
                Mode <code>{outcome.result.mode}</code> · seed <code>{outcome.result.seed}</code> ·{" "}
                {outcome.result.composerCalls} Composer call(s) · profiles written:{" "}
                {outcome.result.profilesWritten.length > 0
                  ? outcome.result.profilesWritten.join(", ")
                  : "none"}
              </p>
            </DetailsDisclosure>
          </section>
        ) : null}
      </section>

      {!snapshot.hasStats || !stats ? (
        <section className="card analysis-empty" data-testid="analysis-empty">
          <h2>No writing style yet</h2>
          <p>
            Run analysis to learn your English and Arabic writing styles from past emails with
            personal details hidden. Your original emails are never sent to the AI.
          </p>
        </section>
      ) : (
        <>
          <section
            className="analysis-section-stack"
            aria-labelledby="analysis-dashboard-title"
            data-testid="analysis-dashboard"
          >
            <div className="analysis-section-heading">
              <p className="eyebrow">Combined numbers only</p>
              <h2 id="analysis-dashboard-title">Email stats</h2>
              <p className="action-note">
                Based on your past emails; held-back emails are excluded. Emails under{" "}
                {stats.thresholds.shortEmailWords} words are counted as very short.
              </p>
              <DetailsDisclosure summary="Technical details" testId="analysis-stats-details">
                <p className="action-note">
                  Generated {stats.generatedAt} · seed {stats.seed} · mode {stats.mode} · holdout
                  excluded.
                </p>
              </DetailsDisclosure>
            </div>
            {statsLanguages.map((language) => (
              <StatsLanguageCard key={language} bucket={stats.languages[language]} />
            ))}
          </section>

          <section
            className="analysis-section-stack"
            aria-labelledby="analysis-profiles-title"
            data-testid="analysis-profiles"
          >
            <div className="analysis-section-heading">
              <p className="eyebrow">One language at a time</p>
              <h2 id="analysis-profiles-title">Your writing styles</h2>
              <p className="action-note">
                English and Arabic writing styles are learned and shown separately; the other
                language&apos;s files are never used for a draft or for the other language.
              </p>
            </div>
            {profileViews.map((view) => (
              <ProfileCard key={view.language} view={view} />
            ))}
          </section>
        </>
      )}
    </div>
  );
}
