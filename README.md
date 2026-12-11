# AI Asset Sunset: phased retirement for agents, MCP servers and LLM routes

An Omni Gateway policy that retires an asset in three dated phases:

1. **Heads-up.** The asset still works. Every response carries `Deprecation` (RFC 9745), `Sunset` (RFC 8594) and `Link` headers. Buffered JSON responses also get a deprecation object (MCP `_meta`, A2A `metadata`).
2. **Tombstone.** The upstream is no longer called. The policy answers in the caller's own protocol:
   - MCP: a tool result with `isError:true`, so the model can read it.
   - A2A: an `AGENT_SUNSET` ErrorInfo.
   - LLM: an OpenAI-compatible 410.
   - REST: RFC 9457 problem+json.

   Each answer names the successor, the dates and the contact.
3. **Switch-off.** You remove the instance. The policy logs a reminder until you do.

> **Community policy.** Published via p4a.ai and licensed under Apache-2.0. **Not a MuleSoft product and not supported by MuleSoft.** It is built on the GA PDK 1.10 and GA Omni Gateway features. Test in a sandbox before production.

## Quick facts
| | |
|---|---|
| Asset types | `http`, `rest`, `mcp`, `a2a`, `a2a_v1`, `llm` |
| Min. gateway | Omni Gateway 1.12.1 (declared `--min-runtime-version`; PDK stop-iteration needs ≥ 1.11.4); tested on managed 1.14.4 |
| PDK | 1.10.0, Rust 1.89 (PDK 1.10 deps need it), `wasm32-wasip1` |
| Placement | **After** your auth policy (Client ID Enforcement / JWT); for MCP, after MCP Support |
| Identity | Only from the PDK `Authentication` object, never from raw headers |
| Fail mode | Invalid config: pass-through before `sunsetAt`, minimal 410 after it |
| Local Mode | Works; violations and alerts are unavailable there |

## Layout
```
ai-asset-sunset-definition/   gcl.yaml (schema), exchange.json, Makefile
ai-asset-sunset-flex/         Cargo.toml, src/{lib,phase,notice,tests}.rs, playground/, Makefile
docs/                         the 4 catalog tabs: overview, configuration, examples, faq
```

## Build and test
```sh
cd ai-asset-sunset-definition && make build          # needs anypoint-cli-v4 PDK plugin
cd ../ai-asset-sunset-flex && cargo test             # 64 unit + pdk-unit tests
make build-asset-files && make build && make run      # local Flex 1.12.1 in Docker
```
See `../test-plan.md` for the full local and online test plan, and `../red-team-10-attacks.md` for the threat model.

## Validation status (2026-12-10)
- `cargo test`: 64/64 (unit + pdk-unit), including the P4A review fixes (GitHub issues #1–#3), chunked-response decoration (1.0.1) and mutation checks.
- Integration tests against A2D mocks (MCP, A2A v0.3 + v1.0, LLM) on managed Omni Gateway and in Local Mode: see `test-report-2026-12-10-a2d.md` in the project folder.

## Changes
- **1.0.3** (2026-12-11): loud configuration errors. An invalid date (trailing comma, no offset, wrong order) or an out-of-range / out-of-enum value is now reported: one `config_invalid` start-up log line (field + reason, never the value) and `x-p4a-sunset-config-error: <fields>` on every response. Behaviour is unchanged (pass through before sunset, 410 after). The date fields carry a `pattern` so the API Manager form rejects malformed dates while typing. Docs: tombstone shapes (Examples), shared Log Search FAQ note.
- **1.0.2** (2026-12-11): code style only, no behaviour change. `cargo fmt` applied, `cargo clippy --all-targets` clean (GitHub issue #6).
- **1.0.1** (2026-12-10): heads-up body notice also on chunked MCP / A2A JSON responses (new `bufferChunkedResponses`, default true); chunked bodies over `maxBodyRewriteBytes` pass unchanged.
- **1.0.0** (2026-12-10): P4A review fixes #1–#5.

## Related
- Data Contract Version Gate (p4a): version-based deprecation, driven by a client-declared contract version.
- A companion ruleset for notice-period rules is planned (not in the P4A catalog yet).
- Skill `ai-asset-sunset`: plan, apply, notify and run the switch-off gate.
