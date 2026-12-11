# Configuration

| Property | Type | Default | Notes |
|---|---|---|---|
| `deprecationAt` | string (RFC 3339 + offset) | required | Start of heads-up |
| `sunsetAt` | string | required | Start of tombstone; must be after `deprecationAt` |
| `switchOffAt` | string | required | Planned removal; ≥ `sunsetAt` |
| `message` | string ≤ 500 | generic | Shown to humans and LLMs |
| `successorName` / `successorUrl` | string | "" | Shown from Date 1 (heads-up) onwards. `successorUrl` also goes into `Link rel="successor-version"`, following the same `disclosure` rule as the JSON notice |
| `docsUrl` | string | "" | Public notice; `Link rel="deprecation"` |
| `contactName` / `contactEmail` | string | "" | Use a role mailbox. Shown only to identified callers under `standard` |
| `protocol` | auto/mcp/a2a/llm/http | auto | Forces the response shape. `auto` uses headers and path first; for a small JSON POST with a declared `content-length` it peeks the JSON-RPC method, so A2A v0.3 (`message/send` without an `a2a-version` header) and v1.0 (`SendMessage` …) are recognised in heads-up too. Set `mcp` or `a2a` explicitly on an MCP server or agent to skip the peek and to enable task grace |
| `mcpTombstoneStyle` | toolResult/jsonRpcError | toolResult | `toolResult` is LLM-visible |
| `llmTombstoneStyle` | error/assistantMessage | error | `assistantMessage` is for human chat UIs only, never for streams |
| `disclosure` | minimal/standard/full | standard | See FAQ |
| `injectBodyMetadata` | boolean | true | Heads-up MCP / A2A JSON responses ≤ `maxBodyRewriteBytes` get the notice object. SSE, compressed, LLM and REST responses get headers only |
| `bufferChunkedResponses` | boolean | true | Also decorate MCP / A2A JSON responses sent without a `content-length` (chunked). A chunked body over `maxBodyRewriteBytes` is forwarded unchanged. Turn off if the asset can answer with JSON over the gateway buffer limit (1 MB default), see *Body buffering* |
| `annotateToolDescriptions` | boolean | false | Appends the notice to MCP tool descriptions in heads-up |
| `maxBodyRewriteBytes` | integer | 262144 | 1 KiB – 1 MiB. Cap for every body the policy reads: heads-up JSON responses it decorates, and JSON requests it peeks or answers in tombstone. Non-JSON, compressed or larger bodies are never buffered (see below) |
| `taskGraceMinutes` | integer | 1440 | Running A2A/MCP task follow-ups keep working after sunset (capped at `switchOffAt`). **Only when `protocol` is `mcp` or `a2a`**, never in `auto` |
| `identifyYourselfAt` | string | "" | From this date, anonymous callers get the tombstone |
| `brownouts[]` | `{start, durationMinutes}` | [] | Must lie inside heads-up |
| `exemptions[]` | `{clientId, until, reason}` | [] | Authenticated `client_id` only. Capped at `switchOffAt` |
| `emitViolation` | boolean | **false** | Raises a Policy Violation **only when the policy answers locally** (tombstone, brownout, identify-yourself), never for forwarded heads-up calls. Never overwrites another policy's violation. See *Violation volume* below |
| `cacheClampSeconds` | integer | 3600 | Clamps MCP `ttlMs` / agent-card `max-age` in heads-up |

## Body buffering

| Request | Heads-up | Tombstone / brownout |
|---|---|---|
| JSON (`application/json`, `*+json`), uncompressed, `content-length` ≤ `maxBodyRewriteBytes` | Peeked only in `protocol: auto` when no protocol header is present | Buffered, so the answer echoes the JSON-RPC `id` / LLM `stream` flag |
| JSON without `content-length` (chunked, some HTTP/2 clients) | Not peeked: headers only | Buffered (the asset is retired; the id is needed); ignored above the cap |
| Anything else: uploads, form data, binary, compressed, larger bodies | Never buffered | Never buffered: answered from the headers alone (REST → RFC 9457 410, MCP → tool error with `id: null`) |

**Responses (heads-up).** MCP / A2A JSON responses with a declared length ≤ `maxBodyRewriteBytes` are decorated; with a larger declared length they are never buffered. Chunked JSON responses are buffered while `bufferChunkedResponses` is on and left unchanged when the body turns out larger than the cap. A chunked response larger than `FLEX_DOWNSTREAM_CONNECTION_BUFFER_LIMIT_BYTES` cannot be rescued once buffered (measured: a 2 MB chunked body was cut off after the headers), so switch `bufferChunkedResponses` off for assets with very large JSON results. SSE, LLM and REST responses are never buffered.

The heads-up request peek requires a declared length on purpose: a live asset must never reach the gateway's `FLEX_DOWNSTREAM_CONNECTION_BUFFER_LIMIT_BYTES` (default 1 MB, answered with a 500) because of this policy.

## Violation volume

With `emitViolation: true`, expect at most **one violation per locally answered request**: every tombstoned call after `sunsetAt`, every call inside a brownout window, and every anonymous call after `identifyYourselfAt`. Forwarded heads-up traffic, however busy, produces none; it is recorded as one `[ai-asset-sunset]` evidence log line per call instead. The gateway keeps one violation per request, so leave it off if another policy on the same instance relies on Policy Violation alerts.

## Failure behaviour

- Invalid timeline before `sunsetAt`: pass-through, never silent (see below).
- Invalid timeline after `sunsetAt` (if `sunsetAt` still parses): minimal 410 without reading the body.
- Out-of-enum or out-of-range values (`protocol`, `disclosure`, tombstone styles, `maxBodyRewriteBytes`, `taskGraceMinutes`, `cacheClampSeconds`, brownout `durationMinutes`, an overlong `message`): the documented default or the nearest limit is used, and the field is reported.

## Loud configuration errors

Every configuration problem is reported two ways, naming the **field** and never its value:
- one `config_invalid` log line at start-up (`mode`: `fail-open`, `fail-closed` or `normalised`, plus `field` and `reason` per issue);
- the response header `x-p4a-sunset-config-error: <field>[,<field>…]` on every response, including the 410 of a fail-closed policy.

A valid configuration never carries the header. The three dates are checked as RFC 3339 with offset (for example `2027-01-01T00:00:00Z`, no trailing characters), `deprecationAt` < `sunsetAt` ≤ `switchOffAt`, and brownouts inside the heads-up phase. The API Manager form rejects malformed dates while you type (pattern) and enforces enums, ranges and the dropdowns; it does not check the date order, so the policy does.
- The policy has no external dependency, so there is nothing else to fail.
