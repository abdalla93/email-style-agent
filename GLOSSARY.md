# Email Style Agent

A Windows desktop app that learns one person's email voice from their sent mail, drafts and
replies in that voice, suggests answers and values from their history, and improves from
feedback. Text reaches a model only from the Safe Zone; everything else stays local.

Canonical terms below govern identifiers, tests, and docs. User-facing UI copy uses the
`_UI label_` line where present, and `_Avoid_` words may appear inside UI labels only (never in
identifiers, tests, or docs). Terms without a `_UI label_` are not shown in the UI.

## Product

**App**:
The installed Windows program that owns the interface, the privacy boundary, and the workflow.
_Avoid_: Agent, tool, client

**Workspace**:
The folder that holds one person's mail-derived data, learned style, drafts, and settings.
_UI label_: Your folder
_Avoid_: Project, repo, vault, profile

**Composer**:
The model-driven writing step that turns a prepared Draft Request and Safe Zone context into
Options.
_Avoid_: Agent, brain, chatbot, LLM

**Draft Request**:
The structured input to a Draft: email type, language, recipient, and context.
_UI label_: Email details
_Avoid_: Prompt, query, command

**Draft**:
The saved result of one Draft Request: three Options, their check results, and provenance.
_UI label_: Draft
_Avoid_: Session, email, generation

**Option**:
One of the three candidate texts in a Draft.
_UI label_: Option
_Avoid_: Variation, choice

**Final**:
The chosen and possibly edited text of a Draft, as it leaves the App.
_UI label_: Final text
_Avoid_: Sent email, output

**Restore**:
Replacing Placeholders with Facts locally, for the user's eyes or clipboard.
_UI label_: Show real details
_Avoid_: Unmask, fill, apply

## Zones and identity

**Private Zone**:
The data area holding raw mail, mappings, real Facts, and review material. Local processing may
read it; the model never receives it.
_UI label_: Stays on this PC (plain sentence; zone name only on Advanced screens)
_Avoid_: Private tier, raw data, vault

**Safe Zone**:
The data area holding redacted and derived text that the App may send to the model.
_UI label_: Safe to share with the AI (plain sentence; zone name only on Advanced screens)
_Avoid_: Safe tier, sanitized data

**Redaction**:
The local process of replacing identifying or sensitive values in mail text with Placeholders.
_UI label_: Hiding personal details
_Avoid_: Sanitization, masking, scrubbing

**Redaction Audit**:
The automated check that Safe Zone text contains no residual Private Zone values; it must report
zero before a Checkpoint passes.
_UI label_: Privacy check
_Avoid_: Scan, scan report

**Placeholder**:
A stable token in Safe Zone text that stands for a Fact.
_UI label_: Hidden detail (token still shown as `[NAME_1]`)
_Avoid_: Mask, slot, variable

**Fact**:
A real value such as a name, amount, or date, kept locally behind a Placeholder.
_UI label_: Real detail
_Avoid_: Value, secret, PII

**Recipient Alias**:
A stable pseudonym for one email address.
_Avoid_: Recipient id, contact, person

**Recipient Category**:
A relationship class such as manager, client, or vendor, used to select style and suggestions.
_UI label_: Relationship (Manager, Client, Vendor…)
_Avoid_: Recipient type, group

## Style and learning

**Style Profile**:
The learned description of how one person writes in one language.
_UI label_: Writing style
_Avoid_: Profile, persona, voice model

**Variation**:
One recurring way the person writes a given email type, described by a skeleton, length range,
and share.
_UI label_: Pattern
_Avoid_: Option, variant

**Exemplar**:
A redacted past email retrieved as a style reference for a Draft.
_UI label_: Past email example
_Avoid_: Example, sample, few-shot

**Answer Bank**:
The collection of past answers, commitments, and values that can be suggested.
_UI label_: Saved answers
_Avoid_: FAQ, knowledge base

**Answer Entry**:
One topic record in the Answer Bank, with a pattern, values seen, provenance, and Sensitivity
Class.
_UI label_: Saved answer
_Avoid_: Suggestion, answer, row

**Suggestion**:
A candidate answer or value offered from the Answer Bank during a Draft.
_UI label_: Suggested answer
_Avoid_: Recommendation, Option

**Sensitivity Class**:
The handling policy for an Answer Entry: LOW (safe to show), MASKED (Placeholder only), or
NEVER STORE.
_UI label_: Privacy handling — LOW: Show normally; MASKED: Show as hidden detail; NEVER STORE: Never save
_Avoid_: Tier, privacy level

**Pick**:
The user's choice of one Option.
_UI label_: Chosen option
_Avoid_: Selection, vote

**Edit**:
A change the user makes between a chosen Option and the Final.
_UI label_: Your changes
_Avoid_: Revision, correction

**Lesson**:
A durable preference generalized from Picks and Edits.
_UI label_: Learned preference (screen: What I've learned)
_Avoid_: Rule, feedback

**Snapshot**:
A reversible copy of the learning state, taken before a change.
_UI label_: Restore point
_Avoid_: Backup, commit

**Holdout**:
Threads reserved from learning and retrieval so drafts can be evaluated against them.
_UI label_: Held-back emails (Advanced/stats only)
_Avoid_: Test set, validation set

**Pilot**:
The small first batch of mail processed for review before the full run.
_UI label_: Test run (screen: Try a few emails)
_Avoid_: Sample, trial

**Checkpoint**:
A mandatory human review gate that must be passed before work continues.
_UI label_: Review step — Checkpoint 1: Review step 1: Check hidden details; Checkpoint 2: Review step 2: Saved answers
_Avoid_: Approval, gate

## Checks

**Voice Check**:
The deterministic test that an Option matches the Style Profile's length, greetings, phrases,
and language habits.
_UI label_: Style match
_Avoid_: Style check, tone check

**Fact Check**:
The deterministic test that every number, date, and commitment in an Option traces to the Draft
Request or to an accepted Suggestion.
_UI label_: Facts check
_Avoid_: Verification, truth check

## Integration

**Source**:
One mail account or export added to a Workspace. Its Adapter turns its Sent mail into `.eml` files,
and every email records which Source it came from.
_UI label_: Mail import (screen: Your mail; button: Add mail)
_Avoid_: Account, provider, mailbox

**Source Type**:
The kind of a Source — its mail route and Adapter, such as Outlook classic PST, Gmail Takeout,
MBOX file, EML files, Thunderbird, IMAP, or Microsoft Graph.
_Avoid_: Provider, provider type, account type

**File Source**:
A Source whose Adapter converts a user-supplied local export into `.eml` files without contacting a
mail server.
_UI label_: File export
_Avoid_: Local source, offline source, import file

**Network Source**:
A Source whose Adapter reads Sent mail read-only from a mail server using its Source Credentials
and writes `.eml` files.
_UI label_: Connected mailbox (read-only)
_Avoid_: Connected account, online account, mailbox sync

**Source Credentials**:
The secret for one Network Source — an IMAP app password or a Microsoft Graph refresh token —
stored only in Windows Credential Manager.
_UI label_: Mailbox password / Microsoft sign-in
_Avoid_: Token file, password vault, provider key

**Adapter**:
The per-Source-Type converter that turns a Source's Sent mail into plain `.eml` files.
_Avoid_: Importer, connector, parser

**Provider**:
The model service the App is configured to use.
_UI label_: AI service
_Avoid_: Provider profile, account, API

**Session**:
An OpenCode conversation. The App produces Drafts, never Sessions.
_Avoid_: Conversation, chat

**OpenCode Agent**:
The tool-using agent of the OpenCode runtime, a separate product from the App.
_Avoid_: Agent, Composer
