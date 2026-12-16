# Email Style Agent

A Windows desktop app that learns one person's email voice from their sent mail, drafts and
replies in that voice, suggests answers and values from their history, and improves from
feedback. Text reaches a model only from the Safe Zone; everything else stays local.

## Product

**App**:
The installed Windows program that owns the interface, the privacy boundary, and the workflow.
_Avoid_: Agent, tool, client

**Workspace**:
The folder that holds one person's mail-derived data, learned style, drafts, and settings.
_Avoid_: Project, repo, vault, profile

**Composer**:
The model-driven writing step that turns a prepared Draft Request and Safe Zone context into
Options.
_Avoid_: Agent, brain, chatbot, LLM

**Draft Request**:
The structured input to a Draft: email type, language, recipient, and context.
_Avoid_: Prompt, query, command

**Draft**:
The saved result of one Draft Request: three Options, their check results, and provenance.
_Avoid_: Session, email, generation

**Option**:
One of the three candidate texts in a Draft.
_Avoid_: Variation, choice

**Final**:
The chosen and possibly edited text of a Draft, as it leaves the App.
_Avoid_: Sent email, output

**Restore**:
Replacing Placeholders with Facts locally, for the user's eyes or clipboard.
_Avoid_: Unmask, fill, apply

## Zones and identity

**Private Zone**:
The data area holding raw mail, mappings, real Facts, and review material. Local processing may
read it; the model never receives it.
_Avoid_: Private tier, raw data, vault

**Safe Zone**:
The data area holding redacted and derived text that the App may send to the model.
_Avoid_: Safe tier, sanitized data

**Redaction**:
The local process of replacing identifying or sensitive values in mail text with Placeholders.
_Avoid_: Sanitization, masking, scrubbing

**Redaction Audit**:
The automated check that Safe Zone text contains no residual Private Zone values; it must report
zero before a Checkpoint passes.
_Avoid_: Scan, scan report

**Placeholder**:
A stable token in Safe Zone text that stands for a Fact.
_Avoid_: Mask, slot, variable

**Fact**:
A real value such as a name, amount, or date, kept locally behind a Placeholder.
_Avoid_: Value, secret, PII

**Recipient Alias**:
A stable pseudonym for one email address.
_Avoid_: Recipient id, contact, person

**Recipient Category**:
A relationship class such as manager, client, or vendor, used to select style and suggestions.
_Avoid_: Recipient type, group

## Style and learning

**Style Profile**:
The learned description of how one person writes in one language.
_Avoid_: Profile, persona, voice model

**Variation**:
One recurring way the person writes a given email type, described by a skeleton, length range,
and share.
_Avoid_: Option, variant

**Exemplar**:
A redacted past email retrieved as a style reference for a Draft.
_Avoid_: Example, sample, few-shot

**Answer Bank**:
The collection of past answers, commitments, and values that can be suggested.
_Avoid_: FAQ, knowledge base

**Answer Entry**:
One topic record in the Answer Bank, with a pattern, values seen, provenance, and Sensitivity
Class.
_Avoid_: Suggestion, answer, row

**Suggestion**:
A candidate answer or value offered from the Answer Bank during a Draft.
_Avoid_: Recommendation, Option

**Sensitivity Class**:
The handling policy for an Answer Entry: LOW (safe to show), MASKED (Placeholder only), or
NEVER STORE.
_Avoid_: Tier, privacy level

**Pick**:
The user's choice of one Option.
_Avoid_: Selection, vote

**Edit**:
A change the user makes between a chosen Option and the Final.
_Avoid_: Revision, correction

**Lesson**:
A durable preference generalized from Picks and Edits.
_Avoid_: Rule, feedback

**Snapshot**:
A reversible copy of the learning state, taken before a change.
_Avoid_: Backup, commit

**Holdout**:
Threads reserved from learning and retrieval so drafts can be evaluated against them.
_Avoid_: Test set, validation set

**Pilot**:
The small first batch of mail processed for review before the full run.
_Avoid_: Sample, trial

**Checkpoint**:
A mandatory human review gate that must be passed before work continues.
_Avoid_: Approval, gate

## Checks

**Voice Check**:
The deterministic test that an Option matches the Style Profile's length, greetings, phrases,
and language habits.
_Avoid_: Style check, tone check

**Fact Check**:
The deterministic test that every number, date, and commitment in an Option traces to the Draft
Request or to an accepted Suggestion.
_Avoid_: Verification, truth check

## Integration

**Source**:
One mail account or export added to a Workspace. Its Adapter turns its Sent mail into `.eml` files,
and every email records which Source it came from.
_Avoid_: Account, provider, mailbox

**Source Type**:
The kind of a Source — its mail route and Adapter, such as Outlook classic PST, Gmail Takeout,
MBOX file, EML files, Thunderbird, IMAP, or Microsoft Graph.
_Avoid_: Provider, provider type, account type

**File Source**:
A Source whose Adapter converts a user-supplied local export into `.eml` files without contacting a
mail server.
_Avoid_: Local source, offline source, import file

**Network Source**:
A Source whose Adapter reads Sent mail read-only from a mail server using its Source Credentials
and writes `.eml` files.
_Avoid_: Connected account, online account, mailbox sync

**Source Credentials**:
The secret for one Network Source — an IMAP app password or a Microsoft Graph refresh token —
stored only in Windows Credential Manager.
_Avoid_: Token file, password vault, provider key

**Adapter**:
The per-Source-Type converter that turns a Source's Sent mail into plain `.eml` files.
_Avoid_: Importer, connector, parser

**Provider**:
The model service the App is configured to use.
_Avoid_: Provider profile, account, API

**Session**:
An OpenCode conversation. The App produces Drafts, never Sessions.
_Avoid_: Conversation, chat

**OpenCode Agent**:
The tool-using agent of the OpenCode runtime, a separate product from the App.
_Avoid_: Agent, Composer
