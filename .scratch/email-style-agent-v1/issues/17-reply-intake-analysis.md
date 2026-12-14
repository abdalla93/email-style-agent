# 17: Reply intake: local redaction + analysis

**What to build:** The Reply screen: the user pastes or drops an incoming email; it is written only to the Private Zone inbox and processed locally by `redact_incoming.py` (sanitize, injection-scan, redact, mapping in the Private Zone). The app shows the redacted, `<untrusted_email>`-wrapped preview and an injection warning when flagged, then the Composer returns a 2–3 line analysis: sender category, language, tone (friendly/neutral/angry/urgent), every question/request, and deadlines. The app classifies the reply type and retrieves exemplars using the incoming tone. Empty input tells the user to provide the email; raw incoming text never enters a prompt.

**Blocked by:** 09, 05.

**Decision refs:** Q5, Q6, Q7 · ADR 0003

**Status:** ready-for-agent

- [ ] Paste/drop writes only to the Private Zone inbox; raw incoming text never appears in Safe Zone files or Composer prompts (captured-prompt tests).
- [ ] Local redaction reuses the shared sanitize/injection/redaction helpers, keeps mappings in the Private Zone, and flags prompt-injection attempts in one line.
- [ ] Analysis output includes the listed fields; the app asks one clarifying question only when something essential is unclear, and skips it when clear.
- [ ] Reply type classification and exemplar retrieval use the incoming tone and never mix languages.
- [ ] The empty-input path is handled without a model call.
