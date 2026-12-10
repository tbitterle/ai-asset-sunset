# Overview

**AI Asset Sunset** retires an agent, MCP server, LLM route or API on a published schedule. It never surprises the people and agents who call the asset.

| Phase | When | What callers experience |
|---|---|---|
| Heads-up | `deprecationAt` → `sunsetAt` | Normal answers, plus `Deprecation`/`Sunset`/`Link` headers and a machine-readable notice |
| Brownout (optional) | announced windows | Short tombstone windows that wake up clients which ignore headers |
| Tombstone | `sunsetAt` → removal | Only the notice: protocol-correct, LLM-readable, no upstream call |

**How it differs from what is already in the catalog:**
- **Header Injection** (MuleSoft) can add a static `Deprecation` header, but has no dates, no phases and no local answer. This policy adds the timeline, the brownouts, the exemptions and a protocol-correct tombstone.
- **Data Contract Version Gate** (P4A) retires *versions a client declares*. This policy retires *the whole asset* by calendar date. They compose: gate old contract versions on the live asset, sunset the asset itself.
- **Agent Fabric Kill Switch** stops an agent at once, with no notice period. Use it for incidents; use this policy for planned retirement.

**Key caveat:**
- This is a community policy, not supported by MuleSoft.
- It only governs traffic that passes through Omni Gateway. Close direct access to the upstream at sunset.

Who uses it, in AI Control Tower terms:
- **AI Steward:** sets the dates and grants exemptions.
- **AI GRC Expert:** owns the notice-period rules and approves the switch-off.
- **AI Product Owner:** publishes the successor and answers the contact address.

**Empty or minimal config:** only the three dates are required. With `protocol: auto` the policy detects MCP, A2A v0.3 / v1.0, LLM and REST traffic itself. It calls no external service.
