import type { SourceErrorCode } from "./types";

export interface SourceFlowError {
  code?: SourceErrorCode | "form";
  title?: string;
  message: string;
  hint?: string;
}

export function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

export default function SourceErrorAlert({
  error,
}: {
  error: SourceFlowError | null;
}) {
  if (!error) {
    return null;
  }
  return (
    <div
      className="card source-error"
      role="alert"
      data-testid="source-error"
      data-error-code={error.code ?? "form"}
    >
      {error.title ? <h3>{error.title}</h3> : null}
      <p>{error.message}</p>
      {error.hint ? (
        <p className="source-error-hint">
          <span className="field-label">What to do next</span>
          {error.hint}
        </p>
      ) : null}
    </div>
  );
}
