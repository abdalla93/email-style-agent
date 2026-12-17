import { useEffect, useState } from "react";

import DetailsDisclosure from "./DetailsDisclosure";
import { tauriEmailTypesApi } from "./emailTypesApi";
import type { EmailTypesApi } from "./emailTypesApi";
import type {
  EmailTypeLanguageView,
  EmailTypesOutcome,
  EmailTypesSnapshot,
  EmailTypeView,
  SignatureView,
  WeightEntryView,
} from "./types";
import ProviderSwitchButton from "./ProviderSwitchButton";
import "./emailTypes.css";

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

function formatNumber(value: number): string {
  if (!Number.isFinite(value)) {
    return "0";
  }
  if (Number.isInteger(value)) {
    return String(value);
  }
  return value.toFixed(1);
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

function orderedLanguages(present: string[]): string[] {
  const preferred = ["en", "ar", "mixed"];
  const ordered = preferred.filter((language) => present.includes(language));
  for (const language of [...present].sort()) {
    if (!ordered.includes(language)) {
      ordered.push(language);
    }
  }
  return ordered;
}

interface TypeLanguageRow {
  type: EmailTypeView;
  language: string;
  entry: EmailTypeLanguageView;
}

function typeLanguageRows(types: EmailTypeView[]): TypeLanguageRow[] {
  const rows: TypeLanguageRow[] = [];
  for (const type of types) {
    const languages = orderedLanguages(Object.keys(type.languages));
    for (const language of languages) {
      rows.push({ type, language, entry: type.languages[language] });
    }
  }
  return rows;
}

function signatureSourceNote(signature: SignatureView): string {
  switch (signature.source) {
    case "safe_zone":
      return "Copied exactly from the closings of your past emails, with personal details hidden.";
    case "private_redacted":
      return "Copied from signatures stored on this PC, with personal details hidden.";
    case "file":
      return "Loaded from your saved signature template.";
    default:
      return "No real signature was found for this language, so nothing was made up.";
  }
}

function signatureLanguages(snapshot: EmailTypesSnapshot): string[] {
  const keys = Object.keys(snapshot.signatures);
  const ordered = ["en", "ar"].filter((key) => keys.includes(key));
  for (const key of keys.sort()) {
    if (!ordered.includes(key)) {
      ordered.push(key);
    }
  }
  return ordered;
}

function VariationItem({ variation }: { variation: EmailTypeLanguageView["variations"][number] }) {
  return (
    <li
      className="email-types-variation"
      data-testid={`variation-${variation.id}`}
    >
      <div className="email-types-variation-head">
        <span className="email-types-variation-name" dir="auto">
          {variation.name}
        </span>
        <span className="email-types-badge">
          Used in {formatPercent(variation.share)} of emails · {variation.count}
        </span>
      </div>
      <p className="email-types-variation-detail" dir="auto">
        <span className="email-types-variation-label">Description: </span>
        {variation.description}
      </p>
      <p className="email-types-variation-detail email-types-skeleton" dir="auto">
        <span className="email-types-variation-label">Outline: </span>
        {variation.skeleton}
      </p>
      <p className="email-types-variation-detail">
        <span className="email-types-variation-label">Typical length: </span>
        {formatNumber(variation.lengthP10)}–{formatNumber(variation.lengthP90)} words
      </p>
      <DetailsDisclosure
        summary="Technical details"
        testId={`pattern-details-${variation.id}`}
      >
        <p className="email-types-variation-detail">
          <span className="email-types-variation-label">Example ids: </span>
          {variation.exampleIds.join(", ")}
        </p>
      </DetailsDisclosure>
    </li>
  );
}

function WeightRow({ entry }: { entry: WeightEntryView }) {
  return (
    <tr
      data-testid={`weight-row-${entry.typeId}-${entry.language}-${entry.variationId}`}
    >
      <td>
        <DetailsDisclosure
          summary="Show details"
          testId={`weight-details-${entry.typeId}-${entry.language}-${entry.variationId}`}
        >
          <div>
            Type: <code>{entry.typeId}</code>
          </div>
          <div>
            Pattern id: <code>{entry.variationId}</code>
          </div>
        </DetailsDisclosure>
      </td>
      <td>{languageName(entry.language)}</td>
      <td dir="auto">{entry.name}</td>
      <td>{formatPercent(entry.weight)}</td>
      <td>{formatPercent(entry.observedShare)}</td>
      <td>{entry.count}</td>
      <td>{entry.picks}</td>
    </tr>
  );
}

export interface EmailTypesScreenProps {
  api?: EmailTypesApi;
}

export default function EmailTypesScreen({ api = tauriEmailTypesApi }: EmailTypesScreenProps) {
  const [snapshot, setSnapshot] = useState<EmailTypesSnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [reloadToken, setReloadToken] = useState(0);
  const [busy, setBusy] = useState(false);
  const [outcome, setOutcome] = useState<EmailTypesOutcome | null>(null);
  const [requestError, setRequestError] = useState<string | null>(null);
  const [useComposer, setUseComposer] = useState(false);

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

  async function handleAnalyze() {
    setBusy(true);
    setOutcome(null);
    setRequestError(null);
    try {
      const result = await api.analyze(useComposer);
      setOutcome(result);
      if (result.status === "analyzed") {
        setSnapshot(result.snapshot);
      }
    } catch (error: unknown) {
      setRequestError(errorMessage(error));
    } finally {
      setBusy(false);
    }
  }

  if (loading) {
    return (
      <div className="email-types-screen" data-testid="email-types-screen">
        <div className="setup-loading" role="status" data-testid="email-types-loading">
          <span className="spinner" aria-hidden="true" />
          <p>Loading email types…</p>
        </div>
      </div>
    );
  }

  if (loadError || !snapshot) {
    return (
      <div className="email-types-screen" data-testid="email-types-screen">
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="email-types-load-error"
        >
          <h2>Email types screen could not load</h2>
          <p className="failure-message">
            {loadError ?? "The email types snapshot is unavailable."}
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

  const rows = typeLanguageRows(snapshot.types);
  const hasData = snapshot.hasState && rows.length > 0;
  const signatureKeys = signatureLanguages(snapshot);
  const replyMapEntries = Object.entries(snapshot.replyTypeMap);

  return (
    <div className="email-types-screen" data-testid="email-types-screen">
      <header className="page-header">
        <p className="eyebrow">Your writing</p>
        <h1>Email types</h1>
        <p className="page-lede">
          See the kinds of emails you write, the patterns you use for each one, phrases to avoid,
          and your real signatures. Each language is learned separately from past emails with
          personal details hidden.
        </p>
      </header>

      {snapshot.problem ? (
        <section className="card email-types-warning" role="alert" data-testid="email-types-problem">
          <p>{snapshot.problem}</p>
        </section>
      ) : null}

      <section className="card email-types-section" aria-labelledby="email-types-run-title">
        <div className="email-types-card-head">
          <div>
            <p className="eyebrow">Patterns · Frequency · Phrases · Signatures</p>
            <h2 id="email-types-run-title">Analyze email types</h2>
          </div>
          {snapshot.updatedAt ? (
            <span
              className="email-types-badge"
              data-testid="email-types-last-run"
            >
              Updated {snapshot.updatedAt}
            </span>
          ) : null}
        </div>
        <p className="action-note">
          Learn the types of email you write, how often you use each pattern, phrases to avoid,
          and your real signature. Each language is learned separately from past emails with
          personal details hidden.
        </p>
        <label className="email-types-toggle" htmlFor="email-types-use-composer">
          <input
            id="email-types-use-composer"
            data-testid="email-types-use-composer"
            type="checkbox"
            checked={useComposer}
            disabled={busy}
            onChange={(event) => setUseComposer(event.target.checked)}
          />
          Use the Composer to refine type and pattern names (optional)
        </label>
        <div className="profile-actions">
          <button
            type="button"
            className="primary-button"
            onClick={() => void handleAnalyze()}
            disabled={busy}
            aria-busy={busy}
          >
            {busy ? (
              <>
                <span className="spinner" aria-hidden="true" />
                Analyzing…
              </>
            ) : snapshot.hasState ? (
              "Re-analyze email types"
            ) : (
              "Analyze email types"
            )}
          </button>
        </div>
        <DetailsDisclosure summary="Show details" testId="email-types-run-details">
          <p className="action-note">
            Writes <code>profile/email_types/&lt;type&gt;_&lt;lang&gt;.md</code>,{" "}
            <code>{snapshot.weightsPath}</code>, <code>{snapshot.avoidPhrasesPath}</code>,{" "}
            <code>profile/signature_en.txt</code> / <code>signature_ar.txt</code>, and tags index
            rows with type, tone, and relationship across rebuilds. State file:{" "}
            <code>{snapshot.statePath}</code>.
          </p>
        </DetailsDisclosure>

        {requestError ? (
          <section
            className="card result-card result-failure"
            role="alert"
            data-testid="email-types-request-error"
          >
            <h2>Email types action could not run</h2>
            <p className="failure-message">{requestError}</p>
          </section>
        ) : null}

        {outcome?.status === "failure" ? (
          <section
            className="card result-card result-failure"
            role="alert"
            data-testid="email-types-error"
            data-error-code={outcome.code}
          >
            <div className="result-heading">
              <span className="status-mark status-mark-failure" aria-hidden="true" />
              <div>
                <p className="eyebrow">Email types failed</p>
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
              data-testid="email-types-error-hint"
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
          <section className="email-types-warning" data-testid="email-types-result">
            <p>
              Email types updated: {outcome.result.typesCount} type(s) across{" "}
              {outcome.result.typeFiles.length} file(s).
            </p>
            {outcome.result.composerNote ? (
              <p data-testid="email-types-result-note">{outcome.result.composerNote}</p>
            ) : null}
            <DetailsDisclosure summary="Technical details" testId="email-types-result-details">
              <p>
                Wrote {outcome.result.typeFiles.length} type file(s) across{" "}
                {outcome.result.typesCount} type(s); Composer labels:{" "}
                {outcome.result.labelsStatus} ({outcome.result.composerCalls} call(s));{" "}
                {outcome.result.indexUpdated} index row(s) tagged.
              </p>
            </DetailsDisclosure>
          </section>
        ) : null}
      </section>

      {!hasData ? (
        <section className="card email-types-empty" data-testid="email-types-empty">
          <h2>No email types yet</h2>
          <p>
            Choose Analyze email types to learn the kinds of email you write, the patterns you
            use, phrases to avoid, and your real signature templates. Types with fewer than{" "}
            {snapshot.thinBelowEmails} emails are marked as limited data.
          </p>
        </section>
      ) : (
        <>
          <section
            className="email-types-section-stack"
            aria-labelledby="email-types-table-title"
            data-testid="email-types-table"
          >
            <div className="email-types-section-heading">
              <p className="eyebrow">By language</p>
              <h2 id="email-types-table-title">Email types</h2>
              <p className="action-note">
                {snapshot.totalEmails} past email(s) used · languages:{" "}
                {orderedLanguages(Object.keys(snapshot.languages))
                  .map((language) => `${languageName(language)} (${snapshot.languages[language]})`)
                  .join(", ")}
              </p>
            </div>
            <div className="card email-types-table-wrap">
              <table className="email-types-table">
                <thead>
                  <tr>
                    <th scope="col">Type</th>
                    <th scope="col">Language</th>
                    <th scope="col">Emails</th>
                    <th scope="col">Share</th>
                    <th scope="col">Patterns</th>
                  </tr>
                </thead>
                <tbody>
                  {rows.map(({ type, language, entry }) => {
                    const languageTotal = snapshot.languages[language] ?? entry.count;
                    return (
                      <tr
                        key={`${type.id}-${language}`}
                        data-testid={`email-type-row-${type.id}-${language}`}
                      >
                        <td>
                          <strong>{type.label}</strong>
                          <DetailsDisclosure
                            summary="Show details"
                            testId={`email-type-details-${type.id}-${language}`}
                          >
                            <div className="email-types-type-id">
                              Type id: <code>{type.id}</code>
                            </div>
                            <div className="email-types-type-id">
                              Language code: <code>{language}</code>
                            </div>
                            <div className="email-types-type-id">
                              Notes file: <code>{entry.markdownPath}</code>
                            </div>
                          </DetailsDisclosure>
                        </td>
                        <td>
                          <div>{languageName(language)}</div>
                          {entry.thin ? (
                            <span
                              className="email-types-badge email-types-badge-thin"
                              data-testid={`email-types-thin-${type.id}-${language}`}
                            >
                              Limited data (&lt;{snapshot.thinBelowEmails} emails)
                            </span>
                          ) : null}
                        </td>
                        <td>
                          {entry.count} of {languageTotal}
                        </td>
                        <td>{formatPercent(entry.share)}</td>
                        <td>
                          <p className="email-types-muted" dir="auto">
                            When you use it: {entry.whenUsed}
                          </p>
                          <ul className="email-types-variations">
                            {entry.variations.map((variation) => (
                              <VariationItem key={variation.id} variation={variation} />
                            ))}
                          </ul>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          </section>

          <section
            className="email-types-section-stack"
            aria-labelledby="email-types-weights-title"
            data-testid="email-types-weights"
          >
            <div className="email-types-section-heading">
              <p className="eyebrow">Pattern frequency</p>
              <h2 id="email-types-weights-title">How often you use each pattern</h2>
              <p className="action-note">
                Frequencies start from how often you write each pattern and adjust when you choose
                options while writing.
              </p>
              <DetailsDisclosure summary="Technical details" testId="email-types-weights-details">
                <p className="action-note">
                  <code>{snapshot.weights.path}</code>
                  {snapshot.weights.updatedAt ? ` · updated ${snapshot.weights.updatedAt}` : ""}
                  {` · schema ${snapshot.weights.schema} · smoothing ${snapshot.weights.smoothing} · min share ${formatPercent(snapshot.weights.minShare)}`}
                </p>
              </DetailsDisclosure>
            </div>
            <div className="card email-types-section">
              {snapshot.weights.problem ? (
                <p className="failure-message">{snapshot.weights.problem}</p>
              ) : null}
              {snapshot.weights.entries.length === 0 ? (
                <p className="email-types-muted" data-testid="email-types-weights-empty">
                  No pattern frequencies yet.
                </p>
              ) : (
                <div className="email-types-table-wrap">
                  <table className="email-types-table">
                    <thead>
                      <tr>
                        <th scope="col">Details</th>
                        <th scope="col">Language</th>
                        <th scope="col">Pattern</th>
                        <th scope="col">Frequency</th>
                        <th scope="col">Observed</th>
                        <th scope="col">Count</th>
                        <th scope="col">Chosen</th>
                      </tr>
                    </thead>
                    <tbody>
                      {snapshot.weights.entries.map((entry) => (
                        <WeightRow
                          key={`${entry.typeId}-${entry.language}-${entry.variationId}`}
                          entry={entry}
                        />
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </div>
          </section>

          <section
            className="email-types-section-stack"
            aria-labelledby="email-types-avoid-title"
            data-testid="email-types-avoid"
          >
            <div className="email-types-section-heading">
              <p className="eyebrow">Phrases that sound generic or unlike you</p>
              <h2 id="email-types-avoid-title">Phrases to avoid</h2>
              <p className="action-note">
                {snapshot.avoidPhrases.count} phrase(s) to avoid ·{" "}
                {snapshot.avoidPhrases.removed.length} removed because you use them
              </p>
              <DetailsDisclosure summary="Technical details" testId="email-types-avoid-details">
                <p className="action-note">
                  <code>{snapshot.avoidPhrases.path}</code>
                </p>
              </DetailsDisclosure>
            </div>
            <div className="card email-types-section email-types-lists">
              {snapshot.avoidPhrases.phrases.length === 0 ? (
                <p className="email-types-muted">No phrases to avoid stored yet.</p>
              ) : (
                <ul
                  className="email-types-phrase-list"
                  data-testid="email-types-avoid-list"
                >
                  {snapshot.avoidPhrases.phrases.map((phrase) => (
                    <li key={phrase} dir="auto">
                      {phrase}
                    </li>
                  ))}
                </ul>
              )}
              {snapshot.avoidPhrases.removed.length > 0 ? (
                <div data-testid="email-types-avoid-removed">
                  <p className="field-label">Removed because you use them</p>
                  <ul className="email-types-phrase-list">
                    {snapshot.avoidPhrases.removed.map((phrase) => (
                      <li key={phrase} dir="auto">
                        {phrase}
                      </li>
                    ))}
                  </ul>
                </div>
              ) : null}
            </div>
          </section>

          <section
            className="email-types-section-stack"
            aria-labelledby="email-types-signatures-title"
            data-testid="email-types-signatures"
          >
            <div className="email-types-section-heading">
              <p className="eyebrow">Copied from your own emails · never made up</p>
              <h2 id="email-types-signatures-title">Signature templates</h2>
            </div>
            <div className="email-types-signatures">
              {signatureKeys.map((language) => {
                const signature = snapshot.signatures[language];
                return (
                  <article
                    className="email-types-signature"
                    key={language}
                    data-testid={`signature-${language}`}
                  >
                    <h3>{languageName(language)}</h3>
                    {signature.found ? (
                      <>
                        <pre dir="auto" data-testid={`signature-template-${language}`}>
                          {signature.template}
                        </pre>
                        <p className="email-types-muted">{signatureSourceNote(signature)}</p>
                      </>
                    ) : (
                      <p
                        className="email-types-muted"
                        data-testid={`signature-empty-${language}`}
                      >
                        {signatureSourceNote(signature)}
                      </p>
                    )}
                    <DetailsDisclosure
                      summary="Technical details"
                      testId={`signature-details-${language}`}
                    >
                      <p className="email-types-muted">
                        Template file: <code>{signature.path}</code> ·{" "}
                        {signature.count} sample(s) · source {signature.source}
                      </p>
                    </DetailsDisclosure>
                  </article>
                );
              })}
            </div>
          </section>

          {replyMapEntries.length > 0 ? (
            <section
              className="email-types-section-stack"
              aria-labelledby="email-types-reply-map-title"
              data-testid="email-types-reply-map"
            >
              <div className="email-types-section-heading">
                <p className="eyebrow">Used when replying to an email</p>
                <h2 id="email-types-reply-map-title">Reply type alignment</h2>
                <p className="action-note">
                  Replies use the closest email type so they follow the same patterns.
                </p>
                <DetailsDisclosure
                  summary="Technical details"
                  testId="email-types-reply-map-details"
                >
                  <p className="action-note">
                    {replyMapEntries
                      .map(([reply, canonical]) => `${reply} → ${canonical}`)
                      .join(" · ")}
                  </p>
                </DetailsDisclosure>
              </div>
            </section>
          ) : null}
        </>
      )}
    </div>
  );
}
