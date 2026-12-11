# Examples

## Heads-up for an MCP server, with two brownouts and one exemption
```json
{
  "deprecationAt": "2026-12-01T00:00:00Z",
  "sunsetAt": "2027-01-15T00:00:00Z",
  "switchOffAt": "2027-02-15T00:00:00Z",
  "message": "The orders MCP server v1 is being retired.",
  "successorName": "orders-mcp-v2",
  "successorUrl": "https://gw.example.com/orders-mcp-v2/mcp",
  "docsUrl": "https://example.com/deprecations/orders-mcp-v1",
  "contactEmail": "ai-platform@example.com",
  "brownouts": [
    {"start": "2026-12-15T09:00:00Z", "durationMinutes": 60},
    {"start": "2027-01-05T09:00:00Z", "durationMinutes": 240}
  ],
  "exemptions": [{"clientId": "7f3c…", "until": "2027-01-29T00:00:00Z", "reason": "CHG-4711 payroll freeze"}]
}
```

## What an MCP client sees in tombstone (`tools/call`)
```json
{"jsonrpc":"2.0","id":42,"result":{
  "content":[{"type":"text","text":"[DEPRECATED SERVICE] The orders MCP server v1 is being retired. Sunset: 2027-01-15T00:00:00+00:00. Use the replacement 'orders-mcp-v2' (https://gw.example.com/orders-mcp-v2/mcp). Details: https://example.com/deprecations/orders-mcp-v1"}],
  "isError":true,
  "_meta":{"ai.p4a/deprecation":{"status":"sunset","phase":"tombstone","sunsetAt":"2027-01-15T00:00:00+00:00"}}}}
```

## What an MCP client sees in tombstone (`tools/list`)
The retired server answers `tools/list` with one stand-in tool, so a client that lists tools still learns why. There is no JSON-RPC protocol error here on purpose: most MCP clients treat a protocol error as a broken server and retry, while a normal result with the notice is shown to the model.
```json
{"jsonrpc":"2.0","id":7,"result":{
  "tools":[{"name":"get_deprecation_info","description":"[DEPRECATED SERVICE] The orders MCP server v1 is being retired. Sunset: 2027-01-15T00:00:00+00:00. Use the replacement 'orders-mcp-v2'.","inputSchema":{"type":"object","properties":{}}}],
  "_meta":{"ai.p4a/deprecation":{"status":"sunset","phase":"tombstone","sunsetAt":"2027-01-15T00:00:00+00:00"}}}}
```

## What an MCP client sees in tombstone (`tools/call`)
A tool call returns `isError: true` plus the same notice as `structuredContent`, so the model can read it and tell the user (shape above, with `structuredContent` added). Calling `get_deprecation_info` itself returns the notice with `isError: false`. With `mcpTombstoneStyle: jsonRpcError` the answer is a JSON-RPC error with code -31001 instead.

## Heads-up response headers
```
deprecation: @1796083200
sunset: Fri, 15 Jan 2027 00:00:00 GMT
link: <https://example.com/deprecations/orders-mcp-v1>; rel="deprecation", <https://gw.example.com/orders-mcp-v2/mcp>; rel="successor-version"
x-p4a-sunset-phase: heads-up
```

## Agent (A2A v0.3 and v1.0) with Policy Violation alerts at sunset
```json
{
  "deprecationAt": "2027-03-01T00:00:00Z",
  "sunsetAt": "2027-04-01T00:00:00Z",
  "switchOffAt": "2027-05-01T00:00:00Z",
  "message": "The quote agent v1 is being retired.",
  "successorName": "quote-agent-v2",
  "protocol": "a2a",
  "taskGraceMinutes": 1440,
  "emitViolation": true
}
```
A v0.3 `message/send` and a v1.0 `SendMessage` both get the notice in `result.metadata["ai.p4a/deprecation"]` during heads-up, and an `AGENT_SUNSET` error after `sunsetAt`. Violations start with the first tombstoned call.

## LLM route, anonymous callers cut off early
```json
{
  "deprecationAt": "2027-01-10T00:00:00Z",
  "sunsetAt": "2027-02-10T00:00:00Z",
  "switchOffAt": "2027-03-10T00:00:00Z",
  "message": "Route gpt-legacy is retired; use the default route.",
  "protocol": "llm",
  "identifyYourselfAt": "2027-01-24T00:00:00Z"
}
```

## A broken date, as the caller sees it
With `sunsetAt: "2027-01-01T00:00:00Z,"` (trailing comma) before the real sunset, traffic still flows and the response carries `x-p4a-sunset-config-error: sunsetAt`; the gateway log has one `config_invalid` line with `"mode":"fail-open"`.
