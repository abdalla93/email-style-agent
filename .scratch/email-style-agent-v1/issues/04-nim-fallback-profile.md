# 04: NVIDIA NIM fallback profile

**What to build:** A second Provider profile in Settings for NVIDIA NIM: the user pastes an `nvapi-` key, it is stored in Windows Credential Manager and never displayed again, a test call goes directly over HTTPS to the OpenAI-compatible endpoint with `deepseek-ai/deepseek-v4.1-flash`, and the user can switch to this profile in one click from a free-limit error.

**Blocked by:** 01 (can run in parallel with 02–03).

**Decision refs:** Q15, Q21.

**Status:** ready-for-agent

- [ ] Settings lists the free OpenCode profile (default) and the NVIDIA NIM fallback profile; switching is explicit and persisted.
- [ ] Pasting a key stores it in Windows Credential Manager; the key is never re-displayed, logged, or written to Workspace or settings files.
- [ ] A test call returns or streams a reply from the NIM endpoint; 401/402/429 map to clear messages with a switch-profile hint where relevant.
- [ ] Workflow-seam tests use a mock HTTP endpoint and cover success, auth failure, rate limit, and key non-disclosure.
- [ ] The prompt path is identical for both profiles (the writer-only prompt is reused).
