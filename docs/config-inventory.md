# Config inventory: AI Asset Sunset

Source: `ai-asset-sunset-definition/gcl.yaml` (`spec.properties`). Generated 2026-12-11, read-only inventory. No source file changed.

| Field | Type | Default (as written) | Empty value meaningful? | Schema constraints | Sensitive? | Note |
|---|---|---|---|---|---|---|
| deprecationAt | string | none | no | required; RFC 3339 with offset (description only, no format key) | no | Empty would silently skip heads-up phase |
| sunsetAt | string | none | no | required; RFC 3339 with offset (description only) | no | Tombstone start; empty = wrong phase |
| switchOffAt | string | none | no | required; RFC 3339 with offset (description only) | no | Informational; caps taskGraceMinutes and exemptions |
| message | string | "This service is deprecated and will be retired." | no | max 500 chars (description only) | no | Empty = blank notice; fall back to default |
| successorName | string | "" | unclear | none | no | Empty could mean "no successor" or "forgot to set" |
| successorUrl | string | "" | unclear | none | no | Same ambiguity; omitted silently |
| docsUrl | string | "" | no | none | no | Empty omits Link rel="deprecation" silently |
| contactName | string | "" | no | none | no | Owner role; empty hides contact |
| contactEmail | string | "" | no | none | no | Role mailbox, shown only to identified callers |
| protocol | string (enum) | auto | no | enum [auto, mcp, a2a, llm, http] | no | Empty not a valid enum value |
| mcpTombstoneStyle | string (enum) | toolResult | no | enum [toolResult, jsonRpcError] | no | toolResult recommended |
| llmTombstoneStyle | string (enum) | error | no | enum [error, assistantMessage] | no | assistantMessage risky for agent pipelines |
| disclosure | string (enum) | standard | no | enum [minimal, standard, full] | no | full shows everything to everyone |
| injectBodyMetadata | boolean | true | yes | none | no | false removes body-level deprecation object |
| bufferChunkedResponses | boolean | true | yes | none | no | false = chunked JSON not decorated; memory trade-off |
| annotateToolDescriptions | boolean | false | yes | none | no | true appends notice to every MCP tool description |
| maxBodyRewriteBytes | integer | 262144 | no | min 1024, max 1048576 | no | Out-of-range behaviour not stated in gcl.yaml |
| taskGraceMinutes | integer | 1440 | yes | min 0, max 20160 | no | 0 = no grace for running tasks; only with explicit mcp/a2a |
| identifyYourselfAt | string | "" | yes | RFC 3339, optional | no | Empty = feature off (documented default); bad date silently disables it |
| brownouts | array of object | [] | yes | none | no | Empty = no brownout windows |
| brownouts[].start | string | none | no | required (item); RFC 3339 (description only) | no | Unparseable start may never fire |
| brownouts[].durationMinutes | integer | none | no | required (item); min 1, max 1440 | no | Window length |
| exemptions | array of object | [] | yes | none | no | Empty = no exemptions |
| exemptions[].clientId | string | none | no | required (item) | no | Must equal upstream client_id; typo never matches |
| exemptions[].until | string | none | no | required (item); RFC 3339; capped at switchOffAt | no | Bad value may never expire or never apply |
| exemptions[].reason | string | none | no | none | no | Logged as evidence; optional in practice |
| emitViolation | boolean | false | yes | none | no | true = alert on local answers only (tombstone, brownout, identify) |
| cacheClampSeconds | integer | 3600 | yes | min 0 | no | 0 = no caching of tools/list ttl and agent card max-age |

## Required fields

From `required:` : `deprecationAt`, `sunsetAt`, `switchOffAt`.

## Silent-failure risks

- `deprecationAt`, `sunsetAt`, `switchOffAt`: no format or ordering check in the schema (e.g. `sunsetAt` before `deprecationAt`, or a non-RFC-3339 string). Parse-failure behaviour is not documented in gcl.yaml.
- `brownouts[].start`, `exemptions[].until`: a bad value may silently never fire (brownout) or never expire (exemption).
- `exemptions[].clientId`: a typo never matches, so the exemption is silently ineffective.
- `identifyYourselfAt`: an invalid date silently leaves the early identify-yourself tombstone off.
- `successorName`, `successorUrl`, `docsUrl` left empty: successor and Link headers are silently omitted.
- `switchOffAt` passed: the policy keeps answering with only a warning log.
- `emitViolation: false`: tombstone and brownout calls raise no alert.
- `maxBodyRewriteBytes` outside 1024 to 1048576: the bounds are declared but enforcement is not stated.
- `protocol: auto` with a JSON-RPC body above `maxBodyRewriteBytes`: detection falls back to headers only.
