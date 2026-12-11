# AI Asset Sunset v1.0.3: test report (2026-12-11)

Process: research/ai-agents/CLAUDE.md Rules 1-3. Release v1.0.3 (tag), Exchange (org 2704fdb0): `ai-asset-sunset` 1.0.3 + `ai-asset-sunset-flex` 1.0.3. Not submitted to P4A (gate: Thomas).

## What changed (plan S1-S4, X3-X6)
| Task | Result |
|---|---|
| S1 / X4 loud config errors | Invalid dates (trailing comma, no offset, impossible date, wrong order) and out-of-enum / out-of-range values are reported: one `config_invalid` start-up log line (`mode` fail-open / fail-closed / normalised; field + reason, never the value) and header `x-p4a-sunset-config-error: <fields>` on every response incl. the fail-closed 410. Behaviour unchanged (pass through before sunset, 410 after). Date fields carry a GCL `pattern` (form enforces it; X2 decision), enums/min/max already in GCL; the code check stays as backstop (`date-time` format is not enforced by the form). |
| S2 docs | Examples tab shows both tombstone shapes (`tools/list` stand-in tool + `_meta`, `tools/call` isError + structuredContent) and why no JSON-RPC protocol error. Configuration tab: "Loud configuration errors". Overview/Configuration/Examples/FAQ updated (`docs/`). |
| X3 | No list field here is meaningless when empty (`brownouts`, `exemptions` = none), so nothing to default. Empty optional strings / absent enums stay documented defaults (t41). |
| X5 / T10 | `cargo fmt --check` clean, `cargo clippy --all-targets` 0 warnings (toolchain 1.89.0). |
| X6 | Shared F7 wording in FAQ ("Why don't I see every log line in Log Search?"). |

## Unit
`cargo test` **64/64** (53 before; new t37-t47). Mutations (each caught): M7 header not set on the fail-open path (t37-t39, t44), M8 enum check dropped (t42, t43, t44), M9 value leaked into the issue reason (t44), M10 header dropped from tombstone (t43), M11 date-order check removed (t39 + phase test). Earlier M1-M6 still covered by t02/t21/t22/t23/t26-t36.

## Integration (Rule 1: A2D upstreams; MCP c7855f87, agents fff1045a / 64fce74b, LLM 48d6f4ca, REST e642190d)
| Layer | Heads-up | Tombstone | Brownout | Rollback to heads-up | Exemption (CIDE) | Config errors |
|---|---|---|---|---|---|---|
| Managed Omni GW altura-omnigw-a2a 1.14.4, policy 1.0.3 | 10/10 | 13/13 | 2/2 | 10/10 | 4/4 | 8/8 |
| Local Mode Flex 1.12.1 (Docker sunset-local :18081), policy 1.0.3 | 10/10 | 13/13 | 2/2 | 10/10 (first run 8/10: A2D 429, rerun clean) | not run (no CIDE locally) | 8/8 |

Config-error cases (`a2d-test/cfgerr_test.py`, REST mock): 
- Trailing comma, no offset, out-of-enum `disclosure`, out-of-range `maxBodyRewriteBytes`: **refused before they reach the policy.** The API Manager API answers 400 (`pattern` / `enum` / `minimum`) and Flex Local Mode refuses the binding at load ("is invalid (invalid config: property ...)"). So the walkthrough case (`...Z,`) can no longer be saved. Platform finding: on Flex a schema-invalid binding means the policy is not applied (traffic reached the upstream without sunset headers), so keep the code backstop and the schema in sync.
- Pattern-valid but impossible date (2026-13-45), wrong order: pass through + header (upstream marker seen, no phase headers); impossible date after a valid sunsetAt: 410 + header, upstream not called. Valid config: no header.
- `config_invalid` log lines seen in the Local Mode container log (fail-open / fail-closed, field + reason, no values). Managed Log Search was not queried (F7 forwarding gap); the header is the managed proof.

## T1-T10 (Tommaso)
| # | Result | Evidence |
|---|---|---|
| T1 | PASS | `emitViolation` default false; t21/t22 (unchanged). Live Monitoring count not repeated, code path untouched since 1.0.1 |
| T2 | PASS | headers-first buffering, t23-t25; live tombstone REST-1 (28 KB octet-stream -> 410, upstream not called) 3/3 phases |
| T3 | PASS | A2A v0.3 + v1.0 detected by method; tombstone + heads-up live on both mocks (managed and local) |
| T4 | PASS | See Also unchanged (Data Contract Version Gate, ruleset = "planned"); catalogue status not re-queried today |
| T5 | PASS | v1.0.3 = Cargo.toml = exchange.json = tag (see git) |
| T6 | PASS | positioning unchanged (Header Injection, Data Contract Version Gate, Kill Switch) |
| T7 | PASS (n/a) | no external calls (FAQ) |
| T8 | PASS | min runtime 1.12.1, stateless |
| T9 | PASS | four tabs in `docs/`; staged submission docTabs to be rebuilt from them |
| T10 | PASS | fmt clean, clippy 0 warnings |

## A2D limitations / exceptions
No Rule-1 exception used in this run (the stub from 2026-12-10 stays for the chunked/fixed cases of 1.0.1, not re-run: unchanged code).
Pitfalls seen: A2D 429 under bursts (one local run); the rig's `aid()` didn't recognise policies listed via `implementationAsset` (fixed in `a2d-test/sunset_rig.py`, `PVER` = 1.0.3).

## Kept / torn down
- Kept: UX instance 21355557 (still policy **1.0.1**, not upgraded; plan says Thomas repoints), asset `altura-ai-asset-sunset-test-server`, Exchange `ai-asset-sunset` / `-flex` 1.0.3, A2D mocks (MCP, agents v0.3/v1.0, LLM, REST).
- Created and removed: instances 21360540-44, client apps 189036666/67, Exchange test assets (agent v03/v10, llm, rest hard-deleted), Docker project sunset-local, `local/conf/registration.yaml`.
- Leftover: Runtime Manager Local Mode target `altura-sunset-local-103` (created by `flexctl registration create`; not listed by the gateways API, delete in the RM UI).
