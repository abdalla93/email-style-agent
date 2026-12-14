# 03: Bundled Python pipeline + Diagnostics

**What to build:** The app ships a build-time-vendored embedded Python 3.13 runtime and invokes pipeline scripts by absolute path against the Workspace, never requiring Python on the user's machine. A Diagnostics screen runs the pipeline test suite and reports pass/fail counts; pipeline output follows the no-leak rules (counts, ids, paths, or redacted text only).

**Blocked by:** 02.

**Decision refs:** Stack (carried), Q3.

**Status:** ready-for-agent

- [ ] The app runs pipeline entry points under the bundled interpreter without system Python or a runtime pip install.
- [ ] The shared safe-print helper wraps script entry points so failures print only error class, file, and line number — never message text or private data.
- [ ] Diagnostics shows the pipeline test suite result (passed/failed counts) and a smoke roundtrip through the bundled interpreter.
- [ ] Workflow-seam tests run the real embedded interpreter against a temporary Workspace; the build fails if required wheels are missing from the bundle.
- [ ] No pipeline invocation requires runtime pip or network access.
