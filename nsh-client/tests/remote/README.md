# Remote validation handoff

These tests and the fixture are authored, not executed in this task. The task forbids isolated build/check/test/Host/UI runs. Run them once through the integration owner's unified TSX verification, after installing the exact shared inputs recorded in the handoff manifest and implementing the RemoteClient adapter. The fixture uses synthetic data only and never imports native modules or attaches system callbacks.

- `model.test.ts`: official SSH argument limits, provider quota/key restrictions, approval modes and system URL boundaries.
- `controller.test.ts`: scope invalidation, old read rejection, target/challenge/expiry revalidation, mutation receipts, pending/Unknown across remount, sign-out scope transition, read-only previews and callback cancellation.
- `RemotePage.test.tsx`: structured interaction tests using stable IDs, text and roles; each test has a 60 second budget and waits have 30 second budgets.
- `RemoteFixture.tsx`: local synthetic rendering input for screenshot review. Four tabs, provider and SSH dialogs, Unknown/reconciliation, offline Host, account sign-out, quota, read failure and a 200 row SSH list are available without any system picker, clipboard, real account or Host.

Acceptance requires both structured assertions and real rendered screenshots inspected by a model. Capture account, computer access and requests (including scrolled device list), SSH fingerprints/editor and long list, Cloud quota/create/key/delete dialogs, Unknown and error states. At minimum review the desktop opening viewport and scrolled content at 1100×900 and a narrower desktop layout at 820×720; include long names and provider messages to expose clipping. This is a native desktop feature; no browser or mobile support is claimed. Fix fixture state if a screenshot is unreadable. Do not substitute text/geometry assertions for this visual review. No screenshots were produced or reviewed here.

On two failures of the same UI action, stop and inspect accessible labels/test IDs before changing the approach. On three similar tool failures, stop that direction and record verified facts, remaining hypotheses and two alternatives. Inherited frozen directions remain frozen.
