// Copyright 2026 The ai-asset-sunset authors. Licensed under Apache-2.0.
//! pdk-unit lifecycle tests (no Envoy, no Docker). Pure phase/notice logic is tested in
//! `phase.rs` / `notice.rs`; these tests prove the PDK wiring: buffering, Flow::Break,
//! upstream not called, response decoration, local mode.
//!
//! VERIFIED 2026-11-12 (pdk-unit 1.10.0, host/implementation.rs): the unit clock starts at
//! the UNIX epoch (1970-01-01T00:00:00Z). Test dates therefore bracket 1970: PAST = 1969,
//! FUTURE = 1990. Use `tester.sleep(..)` to advance across a boundary.

#[allow(clippy::module_inception)] // file module + inner test module, kept for the pdk-unit layout
mod tests {
    use std::rc::Rc;

    use pdk_unit::{
        TraceBackend, UnitHttpMessage, UnitHttpRequest, UnitHttpResponse, UnitTestBuilder,
    };
    use serde_json::{json, Value};

    const PAST: &str = "1969-01-01T00:00:00Z";
    const PAST2: &str = "1969-06-01T00:00:00Z";
    const FUTURE: &str = "1990-01-01T00:00:00Z";
    const FUTURE2: &str = "1991-01-01T00:00:00Z";

    fn cfg(dep: &str, sun: &str, off: &str, extra: Value) -> String {
        let mut c = json!({
            "deprecationAt": dep, "sunsetAt": sun, "switchOffAt": off,
            "message": "Orders agent v1 is retired.",
            "successorName": "orders-agent-v2",
            "docsUrl": "https://example.com/sunset/orders-v1"
        });
        if let (Some(o), Some(e)) = (c.as_object_mut(), extra.as_object()) {
            for (k, v) in e {
                o.insert(k.clone(), v.clone());
            }
        }
        c.to_string()
    }

    fn heads_up() -> String {
        cfg(PAST, FUTURE, FUTURE2, json!({}))
    }
    fn tombstone() -> String {
        cfg(PAST, PAST2, FUTURE, json!({}))
    }

    fn upstream_json(body: &str) -> Rc<TraceBackend<UnitHttpResponse>> {
        Rc::new(TraceBackend::new(
            UnitHttpResponse::new(200)
                .with_header("content-type", "application/json")
                .with_header("content-length", body.len().to_string())
                .with_body(body.to_string()),
        ))
    }

    fn mcp(method: &str) -> UnitHttpRequest {
        UnitHttpRequest::post()
            .with_path("/mcp")
            .with_header("content-type", "application/json")
            .with_header("mcp-protocol-version", "2025-06-18")
            .with_body(
                json!({"jsonrpc":"2.0","id":42,"method":method,"params":{"name":"get_order"}})
                    .to_string(),
            )
    }

    fn body_json(r: &UnitHttpResponse) -> Value {
        serde_json::from_slice(r.body()).expect("json body")
    }

    // T01 — before deprecationAt nothing changes
    #[test]
    fn t01_active_is_pass_through() {
        let backend = upstream_json(r#"{"ok":true}"#);
        let mut t = UnitTestBuilder::default()
            .with_config(cfg(FUTURE, FUTURE2, "1992-01-01T00:00:00Z", json!({})))
            .with_backend(Rc::clone(&backend))
            .with_entrypoint(crate::configure);
        let r = t.request(UnitHttpRequest::get().with_path("/orders"));
        assert_eq!(r.status_code(), 200);
        assert!(r.header("deprecation").is_none());
        assert!(backend.next().is_some(), "upstream must be called");
    }

    // T02 — heads-up adds RFC 9745 / 8594 headers and still calls upstream
    #[test]
    fn t02_heads_up_headers_and_upstream_called() {
        let backend = upstream_json(r#"{"ok":true}"#);
        let mut t = UnitTestBuilder::default()
            .with_config(heads_up())
            .with_backend(Rc::clone(&backend))
            .with_entrypoint(crate::configure);
        let r = t.request(UnitHttpRequest::get().with_path("/orders"));
        assert_eq!(r.status_code(), 200);
        assert!(r.header("deprecation").unwrap().starts_with('@'));
        assert_eq!(r.header("sunset").unwrap(), "Mon, 01 Jan 1990 00:00:00 GMT");
        assert!(r.header("link").unwrap().contains("rel=\"deprecation\""));
        assert_eq!(r.header("x-p4a-sunset-phase").unwrap(), "heads-up");
        let upstream_req = backend.next().expect("upstream must be called");
        // Issue #1: forwarded heads-up calls never raise a Policy Violation (default false).
        assert!(
            upstream_req.violation().is_none(),
            "heads-up must not raise a violation by default"
        );
    }

    // T03 — heads-up injects _meta into a buffered MCP JSON response
    #[test]
    fn t03_heads_up_mcp_meta() {
        let up = r#"{"jsonrpc":"2.0","id":42,"result":{"content":[{"type":"text","text":"ok"}]}}"#;
        let mut t = UnitTestBuilder::default()
            .with_config(heads_up())
            .with_backend(upstream_json(up))
            .with_entrypoint(crate::configure);
        let r = t.request(mcp("tools/call"));
        let v = body_json(&r);
        assert_eq!(
            v["result"]["_meta"]["ai.p4a/deprecation"]["status"],
            "deprecated"
        );
        assert_eq!(
            v["result"]["content"][0]["text"], "ok",
            "original result untouched"
        );
    }

    // T04 — SSE responses are never buffered or rewritten (headers only)
    #[test]
    fn t04_heads_up_sse_headers_only() {
        let sse = "data: {\"x\":1}\n\n";
        let mut t = UnitTestBuilder::default()
            .with_config(heads_up())
            .with_backend(Rc::new(TraceBackend::new(
                UnitHttpResponse::new(200)
                    .with_header("content-type", "text/event-stream")
                    .with_body(sse),
            )))
            .with_entrypoint(crate::configure);
        let r = t.request(
            UnitHttpRequest::post()
                .with_path("/v1/chat/completions")
                .with_body(r#"{"stream":true}"#),
        );
        assert_eq!(r.body(), sse.as_bytes());
        assert!(r.header("sunset").is_some());
    }

    // T05 — tombstone: MCP tools/call answered locally as LLM-visible tool error, upstream NOT called
    #[test]
    fn t05_tombstone_mcp_tool_result() {
        let backend = upstream_json("{}");
        let mut t = UnitTestBuilder::default()
            .with_config(tombstone())
            .with_backend(Rc::clone(&backend))
            .with_entrypoint(crate::configure);
        let r = t.request(mcp("tools/call"));
        assert_eq!(r.status_code(), 200);
        let v = body_json(&r);
        assert_eq!(v["id"], 42);
        assert_eq!(v["result"]["isError"], true);
        assert_eq!(r.header("cache-control").unwrap(), "no-store");
        assert!(
            backend.next().is_none(),
            "upstream must NOT be called in tombstone"
        );
    }

    // T06 — tombstone: MCP tools/list exposes only get_deprecation_info
    #[test]
    fn t06_tombstone_mcp_tools_list() {
        let mut t = UnitTestBuilder::default()
            .with_config(tombstone())
            .with_entrypoint(crate::configure);
        let v = body_json(&t.request(mcp("tools/list")));
        assert_eq!(v["result"]["tools"][0]["name"], "get_deprecation_info");
    }

    // T07 — tombstone: MCP notification gets 202 with empty body
    #[test]
    fn t07_tombstone_mcp_notification() {
        let mut t = UnitTestBuilder::default()
            .with_config(tombstone())
            .with_entrypoint(crate::configure);
        let r = t.request(
            UnitHttpRequest::post()
                .with_path("/mcp")
                .with_header("content-type", "application/json")
                .with_header("mcp-protocol-version", "2025-06-18")
                .with_body(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
        );
        assert_eq!(r.status_code(), 202);
        assert!(r.body().is_empty());
    }

    // T08 — tombstone: A2A v1 JSON-RPC error with ErrorInfo AGENT_SUNSET
    #[test]
    fn t08_tombstone_a2a_v1() {
        let mut t = UnitTestBuilder::default()
            .with_config(tombstone())
            .with_entrypoint(crate::configure);
        let r = t.request(
            UnitHttpRequest::post()
                .with_path("/")
                .with_header("content-type", "application/json")
                .with_header("a2a-version", "1.0")
                .with_body(r#"{"jsonrpc":"2.0","id":"r1","method":"SendMessage","params":{}}"#),
        );
        let v = body_json(&r);
        assert_eq!(v["error"]["data"][0]["reason"], "AGENT_SUNSET");
        assert_eq!(v["id"], "r1");
    }

    // T09 — tombstone: LLM route returns 410 OpenAI-compatible error
    #[test]
    fn t09_tombstone_llm() {
        let mut t = UnitTestBuilder::default()
            .with_config(tombstone())
            .with_entrypoint(crate::configure);
        let r = t.request(
            UnitHttpRequest::post()
                .with_path("/v1/chat/completions")
                .with_header("content-type", "application/json")
                .with_body(r#"{"model":"gpt-x","messages":[]}"#),
        );
        assert_eq!(r.status_code(), 410);
        assert_eq!(body_json(&r)["error"]["code"], "asset_sunset");
    }

    // T10 — tombstone: plain REST returns RFC 9457 problem+json
    #[test]
    fn t10_tombstone_rest_problem_json() {
        let mut t = UnitTestBuilder::default()
            .with_config(cfg(
                PAST,
                PAST2,
                FUTURE,
                json!({"contactEmail": "ai-platform@example.com"}),
            ))
            .with_entrypoint(crate::configure);
        let r = t.request(UnitHttpRequest::get().with_path("/orders/1"));
        assert_eq!(r.status_code(), 410);
        assert_eq!(
            r.header("content-type").unwrap(),
            "application/problem+json"
        );
        assert!(
            body_json(&r).get("contact").is_none(),
            "anonymous caller must not see contact"
        );
    }

    // T11 — invalid timeline before sunset: fail open
    #[test]
    fn t11_invalid_config_fails_open() {
        let backend = upstream_json("{}");
        let mut t = UnitTestBuilder::default()
            .with_config(cfg("not-a-date", FUTURE, FUTURE2, json!({})))
            .with_backend(Rc::clone(&backend))
            .with_entrypoint(crate::configure);
        assert_eq!(
            t.request(UnitHttpRequest::get().with_path("/"))
                .status_code(),
            200
        );
        assert!(backend.next().is_some());
    }

    // T12 — invalid config AFTER sunset: fail closed (cannot re-open a retired asset by breaking config)
    #[test]
    fn t12_invalid_config_after_sunset_fails_closed() {
        let backend = upstream_json("{}");
        let mut t = UnitTestBuilder::default()
            .with_config(cfg("not-a-date", PAST2, FUTURE, json!({})))
            .with_backend(Rc::clone(&backend))
            .with_entrypoint(crate::configure);
        assert_eq!(
            t.request(UnitHttpRequest::get().with_path("/"))
                .status_code(),
            410
        );
        assert!(backend.next().is_none());
    }

    // T13 — spoofed identity header does NOT grant an exemption
    #[test]
    fn t13_raw_client_id_header_is_not_identity() {
        let mut t = UnitTestBuilder::default()
            .with_config(cfg(
                PAST,
                PAST2,
                FUTURE,
                json!({"exemptions":[{"clientId":"payroll","until":FUTURE}]}),
            ))
            .with_entrypoint(crate::configure);
        let r = t.request(
            UnitHttpRequest::get()
                .with_path("/")
                .with_header("client_id", "payroll")
                .with_header("x-client-id", "payroll"),
        );
        assert_eq!(
            r.status_code(),
            410,
            "exemptions only via the PDK Authentication object"
        );
    }

    // T14 — local mode (no control plane) still works
    #[test]
    fn t14_local_mode() {
        let mut t = UnitTestBuilder::default()
            .local_mode()
            .with_config(tombstone())
            .with_entrypoint(crate::configure);
        assert_eq!(
            t.request(UnitHttpRequest::get().with_path("/"))
                .status_code(),
            410
        );
    }

    // T15 — CR/LF in config never reaches a header
    #[test]
    fn t15_header_injection_from_config() {
        let mut t = UnitTestBuilder::default()
            .with_config(cfg(
                PAST,
                FUTURE,
                FUTURE2,
                json!({"message":"bye\r\nset-cookie: pwn=1"}),
            ))
            .with_backend(upstream_json("{}"))
            .with_entrypoint(crate::configure);
        let r = t.request(UnitHttpRequest::get().with_path("/"));
        assert!(r.header("set-cookie").is_none());
        assert!(!r.header("x-p4a-sunset-notice").unwrap().contains('\n'));
    }

    // T20 — heads-up: successor-version Link only for identified callers (disclosure: standard)
    #[test]
    fn t20_successor_link_only_for_identified_callers() {
        use pdk::authentication::AuthenticationData;
        let conf = cfg(
            PAST,
            FUTURE,
            FUTURE2,
            json!({"successorUrl": "https://gw.example.com/orders-v2"}),
        );
        let mut anon = UnitTestBuilder::default()
            .with_config(conf.clone())
            .with_backend(upstream_json("{}"))
            .with_entrypoint(crate::configure);
        let r = anon.request(UnitHttpRequest::get().with_path("/orders"));
        let link = r.header("link").unwrap_or_default();
        assert!(link.contains("rel=\"deprecation\""));
        assert!(
            !link.contains("successor-version"),
            "anonymous caller must not see the successor link"
        );

        let mut known = UnitTestBuilder::default()
            .with_config(conf)
            .with_backend(upstream_json("{}"))
            .with_entrypoint(crate::configure);
        let auth = AuthenticationData {
            principal: None,
            client_id: Some("sales-bot".into()),
            client_name: Some("Sales Bot".into()),
            properties: Default::default(),
        };
        let r = known.request(
            UnitHttpRequest::get()
                .with_path("/orders")
                .with_authentication_data(auth),
        );
        assert!(
            r.header("link")
                .unwrap_or_default()
                .contains("successor-version"),
            "identified caller sees the successor link"
        );
    }

    // T17 — forged A2A header on a REST path does not unlock task grace (auto mode)
    #[test]
    fn t17_forged_a2a_follow_up_no_grace() {
        let backend = upstream_json("{}");
        let mut t = UnitTestBuilder::default()
            .with_config(cfg(PAST, PAST2, FUTURE, json!({"taskGraceMinutes": 20160})))
            .with_backend(Rc::clone(&backend))
            .with_entrypoint(crate::configure);
        let r = t.request(
            UnitHttpRequest::get()
                .with_path("/v1/tasks/123")
                .with_header("a2a-version", "1.0"),
        );
        assert_eq!(r.status_code(), 410);
        assert!(backend.next().is_none());
    }

    // T18 — a violation set by an earlier policy is not overwritten (needs FilterChainBuilder; manual check in local Flex)

    // T16 — JSON-RPC batch in tombstone answers every request id, skips notifications
    #[test]
    fn t16_tombstone_batch() {
        let mut t = UnitTestBuilder::default()
            .with_config(tombstone())
            .with_entrypoint(crate::configure);
        let r = t.request(
            UnitHttpRequest::post().with_path("/mcp").with_header("content-type", "application/json")
                .with_header("mcp-protocol-version", "2025-06-18")
                .with_body(r#"[{"jsonrpc":"2.0","id":1,"method":"tools/list"},{"jsonrpc":"2.0","method":"notifications/x"},{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"a"}}]"#),
        );
        let v = body_json(&r);
        assert_eq!(v.as_array().unwrap().len(), 2);
    }

    // ---- Tommaso review, GitHub issues #1-#3 (2026-12-10) ----

    fn a2a_body(method: &str) -> String {
        json!({"jsonrpc":"2.0","id":"r7","method":method,"params":{"message":{"role":"user","parts":[{"kind":"text","text":"hi"}]}}}).to_string()
    }

    // T21 (#1) emitViolation defaults to false and never fires on forwarded heads-up calls, even when true
    #[test]
    fn t21_no_violation_on_heads_up_even_when_enabled() {
        let backend = upstream_json(r#"{"ok":true}"#);
        let mut t = UnitTestBuilder::default()
            .with_config(cfg(PAST, FUTURE, FUTURE2, json!({"emitViolation": true})))
            .with_backend(Rc::clone(&backend))
            .with_entrypoint(crate::configure);
        let r = t.request(UnitHttpRequest::get().with_path("/orders"));
        assert_eq!(r.status_code(), 200);
        assert!(backend
            .next()
            .expect("upstream called")
            .violation()
            .is_none());
    }

    // T22 (#1) default config: settings carry emit_violation = false
    #[test]
    fn t22_emit_violation_default_false() {
        let c: crate::generated::config::Config = serde_json::from_str(&heads_up()).unwrap();
        let s = crate::phase::Settings::from_config(&c).ok().unwrap();
        assert!(!s.emit_violation);
    }

    // T23 (#2) tombstone: non-JSON body is NOT buffered/parsed (JSON-RPC id never read)
    #[test]
    fn t23_tombstone_non_json_not_buffered() {
        let backend = upstream_json("{}");
        let mut t = UnitTestBuilder::default()
            .with_config(tombstone())
            .with_backend(Rc::clone(&backend))
            .with_entrypoint(crate::configure);
        let body = r#"{"jsonrpc":"2.0","id":99,"method":"tools/call"}"#;
        let r = t.request(
            UnitHttpRequest::post()
                .with_path("/mcp")
                .with_header("content-type", "application/octet-stream")
                .with_header("content-length", body.len().to_string())
                .with_header("mcp-protocol-version", "2025-06-18")
                .with_body(body),
        );
        assert!(backend.next().is_none(), "upstream must NOT be called");
        let v = body_json(&r);
        assert!(
            v["id"].is_null(),
            "body must not have been parsed for a non-JSON content-type: {v}"
        );
    }

    // T24 (#2) tombstone: plain REST upload answered 410 without buffering, upstream not called
    #[test]
    fn t24_tombstone_rest_upload() {
        let backend = upstream_json("{}");
        let mut t = UnitTestBuilder::default()
            .with_config(tombstone())
            .with_backend(Rc::clone(&backend))
            .with_entrypoint(crate::configure);
        let blob = "x".repeat(4096);
        let r = t.request(
            UnitHttpRequest::post()
                .with_path("/upload")
                .with_header("content-type", "multipart/form-data; boundary=b")
                .with_header("content-length", blob.len().to_string())
                .with_body(blob),
        );
        assert_eq!(r.status_code(), 410);
        assert_eq!(
            r.header("content-type").unwrap(),
            "application/problem+json"
        );
        assert!(backend.next().is_none());
    }

    // T25 (#2) tombstone: JSON above maxBodyRewriteBytes is not buffered (id stays null)
    #[test]
    fn t25_tombstone_oversize_json_not_buffered() {
        let mut t = UnitTestBuilder::default()
            .with_config(cfg(
                PAST,
                PAST2,
                FUTURE,
                json!({"maxBodyRewriteBytes": 1024}),
            ))
            .with_entrypoint(crate::configure);
        let pad = "y".repeat(2000);
        let body =
            json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"pad":pad}}).to_string();
        let r = t.request(
            UnitHttpRequest::post()
                .with_path("/mcp")
                .with_header("content-type", "application/json")
                .with_header("content-length", body.len().to_string())
                .with_header("mcp-protocol-version", "2025-06-18")
                .with_body(body),
        );
        assert!(body_json(&r)["id"].is_null());
    }

    // T26 (#3) heads-up, protocol auto: legacy A2A v0.3 message/send WITHOUT a2a-version header gets result.metadata
    #[test]
    fn t26_heads_up_a2a_v03_auto_decorated() {
        let up = r#"{"jsonrpc":"2.0","id":"r7","result":{"kind":"message","role":"agent","parts":[{"kind":"text","text":"ok"}]}}"#;
        let mut t = UnitTestBuilder::default()
            .with_config(heads_up())
            .with_backend(upstream_json(up))
            .with_entrypoint(crate::configure);
        let b = a2a_body("message/send");
        let r = t.request(
            UnitHttpRequest::post()
                .with_path("/")
                .with_header("content-type", "application/json")
                .with_header("content-length", b.len().to_string())
                .with_body(b),
        );
        let v = body_json(&r);
        assert_eq!(
            v["result"]["metadata"]["ai.p4a/deprecation"]["status"], "deprecated",
            "{v}"
        );
        assert!(v["result"].get("_meta").is_none());
    }

    // T27 (#3) heads-up, protocol auto: A2A v1.0 SendMessage without header is decorated the same way
    #[test]
    fn t27_heads_up_a2a_v10_auto_decorated() {
        let up = r#"{"jsonrpc":"2.0","id":"r7","result":{"message":{"role":"ROLE_AGENT","parts":[{"text":"ok"}]}}}"#;
        let mut t = UnitTestBuilder::default()
            .with_config(heads_up())
            .with_backend(upstream_json(up))
            .with_entrypoint(crate::configure);
        let b = a2a_body("SendMessage");
        let r = t.request(
            UnitHttpRequest::post()
                .with_path("/")
                .with_header("content-type", "application/json")
                .with_header("content-length", b.len().to_string())
                .with_body(b),
        );
        let v = body_json(&r);
        assert_eq!(
            v["result"]["message"]["metadata"]["ai.p4a/deprecation"]["status"], "deprecated",
            "{v}"
        );
        assert!(
            v["result"].get("metadata").is_none(),
            "no unknown sibling next to the v1.0 oneof"
        );
    }

    // T28 (#3) heads-up auto: MCP without mcp headers is detected from the body and gets _meta
    #[test]
    fn t28_heads_up_mcp_auto_body_peek() {
        let up = r#"{"jsonrpc":"2.0","id":1,"result":{"tools":[]}}"#;
        let mut t = UnitTestBuilder::default()
            .with_config(heads_up())
            .with_backend(upstream_json(up))
            .with_entrypoint(crate::configure);
        let b = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
        let r = t.request(
            UnitHttpRequest::post()
                .with_path("/mcp")
                .with_header("content-type", "application/json")
                .with_header("content-length", b.len().to_string())
                .with_body(b),
        );
        assert_eq!(
            body_json(&r)["result"]["_meta"]["ai.p4a/deprecation"]["status"],
            "deprecated"
        );
    }

    // T29 (#2/#3) heads-up: non-JSON POST is not peeked and its response is not rewritten
    #[test]
    fn t29_heads_up_non_json_not_peeked() {
        let up = r#"{"jsonrpc":"2.0","id":1,"result":{"x":1}}"#;
        let backend = upstream_json(up);
        let mut t = UnitTestBuilder::default()
            .with_config(heads_up())
            .with_backend(Rc::clone(&backend))
            .with_entrypoint(crate::configure);
        let b = r#"{"jsonrpc":"2.0","id":1,"method":"message/send"}"#;
        let r = t.request(
            UnitHttpRequest::post()
                .with_path("/")
                .with_header("content-type", "text/plain")
                .with_header("content-length", b.len().to_string())
                .with_body(b),
        );
        assert_eq!(r.body(), up.as_bytes(), "response untouched");
        assert!(r.header("sunset").is_some(), "headers still added");
        assert_eq!(
            backend.next().expect("upstream called").body(),
            b.as_bytes(),
            "request body forwarded unchanged"
        );
    }

    // T30 heads-up: JSON without content-length is never peeked (buffer-limit safety on live assets)
    #[test]
    fn t30_heads_up_unknown_length_json_not_peeked() {
        let up = r#"{"jsonrpc":"2.0","id":"r7","result":{"kind":"message"}}"#;
        let mut t = UnitTestBuilder::default()
            .with_config(heads_up())
            .with_backend(upstream_json(up))
            .with_entrypoint(crate::configure);
        let r = t.request(
            UnitHttpRequest::post()
                .with_path("/")
                .with_header("content-type", "application/json")
                .with_body(a2a_body("message/send")),
        );
        assert_eq!(
            r.body(),
            up.as_bytes(),
            "not detected without a declared length, so not decorated"
        );
    }

    // T31 tombstone: JSON without content-length is still buffered so the JSON-RPC id is echoed
    #[test]
    fn t31_tombstone_unknown_length_json_keeps_id() {
        let mut t = UnitTestBuilder::default()
            .with_config(tombstone())
            .with_entrypoint(crate::configure);
        let r = t.request(
            UnitHttpRequest::post()
                .with_path("/mcp")
                .with_header("content-type", "application/json")
                .with_header("mcp-protocol-version", "2025-06-18")
                .with_body(
                    r#"{"jsonrpc":"2.0","id":77,"method":"tools/call","params":{"name":"a"}}"#,
                ),
        );
        assert_eq!(body_json(&r)["id"], 77);
    }
    fn upstream_chunked(body: &str) -> Rc<TraceBackend<UnitHttpResponse>> {
        Rc::new(TraceBackend::new(
            UnitHttpResponse::new(200)
                .with_header("content-type", "application/json")
                .with_body(body.to_string()),
        ))
    }

    fn mcp_cl(method: &str) -> UnitHttpRequest {
        let b = json!({"jsonrpc":"2.0","id":42,"method":method,"params":{}}).to_string();
        UnitHttpRequest::post()
            .with_path("/mcp")
            .with_header("content-type", "application/json")
            .with_header("mcp-protocol-version", "2025-06-18")
            .with_header("content-length", b.len().to_string())
            .with_body(b)
    }

    // T32 heads-up: chunked (no content-length) MCP JSON response is decorated (real servers answer chunked)
    #[test]
    fn t32_heads_up_chunked_mcp_response_decorated() {
        let up = r#"{"jsonrpc":"2.0","id":42,"result":{"tools":[]}}"#;
        let mut t = UnitTestBuilder::default()
            .with_config(heads_up())
            .with_backend(upstream_chunked(up))
            .with_entrypoint(crate::configure);
        let r = t.request(mcp_cl("tools/list"));
        assert_eq!(
            body_json(&r)["result"]["_meta"]["ai.p4a/deprecation"]["status"],
            "deprecated"
        );
    }

    // T33 heads-up: chunked A2A v1.0 response decorated inside result.message
    #[test]
    fn t33_heads_up_chunked_a2a_v10_decorated() {
        let up = r#"{"jsonrpc":"2.0","id":"r7","result":{"message":{"role":"ROLE_AGENT","parts":[{"text":"ok"}]}}}"#;
        let mut t = UnitTestBuilder::default()
            .with_config(heads_up())
            .with_backend(upstream_chunked(up))
            .with_entrypoint(crate::configure);
        let b = a2a_body("SendMessage");
        let r = t.request(
            UnitHttpRequest::post()
                .with_path("/")
                .with_header("content-type", "application/json")
                .with_header("content-length", b.len().to_string())
                .with_body(b),
        );
        assert_eq!(
            body_json(&r)["result"]["message"]["metadata"]["ai.p4a/deprecation"]["status"],
            "deprecated"
        );
    }

    // T34 heads-up: chunked body over maxBodyRewriteBytes is forwarded byte-for-byte
    #[test]
    fn t34_heads_up_chunked_over_cap_unchanged() {
        let big = "x".repeat(2000);
        let up = format!(r#"{{"jsonrpc":"2.0","id":42,"result":{{"tools":[],"pad":"{big}"}}}}"#);
        let mut t = UnitTestBuilder::default()
            .with_config(cfg(
                PAST,
                FUTURE,
                FUTURE2,
                json!({"maxBodyRewriteBytes": 1024}),
            ))
            .with_backend(upstream_chunked(&up))
            .with_entrypoint(crate::configure);
        let r = t.request(mcp_cl("tools/list"));
        assert_eq!(r.body(), up.as_bytes());
        assert!(r.header("sunset").is_some(), "headers still added");
    }

    // T35 bufferChunkedResponses=false: chunked stays untouched, fixed-length still decorated
    #[test]
    fn t35_buffer_chunked_off() {
        let up = r#"{"jsonrpc":"2.0","id":42,"result":{"tools":[]}}"#;
        let c = cfg(
            PAST,
            FUTURE,
            FUTURE2,
            json!({"bufferChunkedResponses": false}),
        );
        let mut t = UnitTestBuilder::default()
            .with_config(c.clone())
            .with_backend(upstream_chunked(up))
            .with_entrypoint(crate::configure);
        assert_eq!(t.request(mcp_cl("tools/list")).body(), up.as_bytes());
        let mut t2 = UnitTestBuilder::default()
            .with_config(c)
            .with_backend(upstream_json(up))
            .with_entrypoint(crate::configure);
        assert_eq!(
            body_json(&t2.request(mcp_cl("tools/list")))["result"]["_meta"]["ai.p4a/deprecation"]
                ["status"],
            "deprecated"
        );
    }

    // T36 heads-up: chunked SSE and chunked LLM JSON are never buffered
    #[test]
    fn t36_chunked_sse_and_llm_untouched() {
        let sse = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":42,\"result\":{}}\n\n";
        let be = Rc::new(TraceBackend::new(
            UnitHttpResponse::new(200)
                .with_header("content-type", "text/event-stream")
                .with_body(sse.to_string()),
        ));
        let mut t = UnitTestBuilder::default()
            .with_config(heads_up())
            .with_backend(be)
            .with_entrypoint(crate::configure);
        assert_eq!(t.request(mcp_cl("tools/call")).body(), sse.as_bytes());
        let llm = r#"{"id":"c1","object":"chat.completion","choices":[]}"#;
        let mut t2 = UnitTestBuilder::default()
            .with_config(heads_up())
            .with_backend(upstream_chunked(llm))
            .with_entrypoint(crate::configure);
        let b = r#"{"model":"m","messages":[]}"#;
        let r = t2.request(
            UnitHttpRequest::post()
                .with_path("/v1/chat/completions")
                .with_header("content-type", "application/json")
                .with_header("content-length", b.len().to_string())
                .with_body(b),
        );
        assert_eq!(r.body(), llm.as_bytes());
        assert!(r.header("deprecation").is_some());
    }

    // ---- 1.0.3: loud configuration errors (S1 / X4) ----

    const CFG_ERR: &str = "x-p4a-sunset-config-error";

    fn get_with(config: String) -> (UnitHttpResponse, Rc<TraceBackend<UnitHttpResponse>>) {
        let backend = upstream_json(r#"{"ok":true}"#);
        let mut t = UnitTestBuilder::default()
            .with_config(config)
            .with_backend(Rc::clone(&backend))
            .with_entrypoint(crate::configure);
        let r = t.request(UnitHttpRequest::get().with_path("/orders"));
        (r, backend)
    }

    // t37 - the walkthrough case: trailing comma on a date. Pass through, header names the field.
    #[test]
    fn t37_trailing_comma_date_passes_through_with_header() {
        let (r, be) = get_with(cfg(PAST, "1990-01-01T00:00:00Z,", FUTURE2, json!({})));
        assert_eq!(r.status_code(), 200);
        assert_eq!(r.header(CFG_ERR), Some("sunsetAt"));
        assert!(
            r.header("deprecation").is_none(),
            "no half-working heads-up"
        );
        assert!(be.next().is_some());
    }

    // t38 - date without offset
    #[test]
    fn t38_date_without_offset_reported() {
        let (r, _) = get_with(cfg(PAST, FUTURE, "1991-01-01T00:00:00", json!({})));
        assert_eq!(r.status_code(), 200);
        assert_eq!(r.header(CFG_ERR), Some("switchOffAt"));
    }

    // t39 - wrong order
    #[test]
    fn t39_wrong_order_reported() {
        let (r, _) = get_with(cfg(FUTURE2, FUTURE, FUTURE2, json!({})));
        assert_eq!(r.status_code(), 200);
        assert_eq!(r.header(CFG_ERR), Some("deprecationAt"));
        let (r, _) = get_with(cfg(PAST, FUTURE2, FUTURE, json!({})));
        assert_eq!(r.header(CFG_ERR), Some("sunsetAt"));
    }

    // t40 - invalid config after sunset still fails closed, and says why
    #[test]
    fn t40_fail_closed_410_carries_header() {
        let (r, be) = get_with(cfg("not-a-date", PAST2, FUTURE, json!({})));
        assert_eq!(r.status_code(), 410);
        assert_eq!(r.header(CFG_ERR), Some("deprecationAt"));
        assert!(be.next().is_none());
    }

    // t41 - a valid configuration never carries the header (all phases)
    #[test]
    fn t41_valid_config_has_no_header() {
        for c in [
            cfg(FUTURE, FUTURE2, "1992-01-01T00:00:00Z", json!({})),
            heads_up(),
            tombstone(),
        ] {
            let (r, _) = get_with(c);
            assert!(r.header(CFG_ERR).is_none());
        }
        // empty optional strings and absent enums are the documented defaults, not errors
        let (r, _) = get_with(heads_up_with(
            json!({"protocol": "", "identifyYourselfAt": ""}),
        ));
        assert!(r.header(CFG_ERR).is_none());
    }

    fn heads_up_with(extra: Value) -> String {
        cfg(PAST, FUTURE, FUTURE2, extra)
    }

    // t42 - out-of-enum / out-of-range values: documented default is used, field is reported
    #[test]
    fn t42_enum_and_range_values_reported_and_normalised() {
        let (r, be) = get_with(heads_up_with(json!({
            "protocol": "bogus", "disclosure": "everything", "maxBodyRewriteBytes": 5,
            "taskGraceMinutes": -3, "cacheClampSeconds": -1,
            "mcpTombstoneStyle": "x", "llmTombstoneStyle": "y"
        })));
        assert_eq!(r.status_code(), 200);
        let h = r.header(CFG_ERR).expect("header");
        for f in [
            "protocol",
            "disclosure",
            "maxBodyRewriteBytes",
            "taskGraceMinutes",
            "cacheClampSeconds",
            "mcpTombstoneStyle",
            "llmTombstoneStyle",
        ] {
            assert!(h.split(',').any(|x| x == f), "{f} missing in {h}");
        }
        // still a working heads-up
        assert!(r.header("deprecation").is_some());
        assert!(be.next().is_some());
    }

    // t43 - tombstone answers also carry the header when the config was normalised
    #[test]
    fn t43_tombstone_carries_header_when_normalised() {
        let (r, be) = get_with(cfg(
            PAST,
            PAST2,
            FUTURE,
            json!({"disclosure": "everything"}),
        ));
        assert_eq!(r.status_code(), 410);
        assert_eq!(r.header(CFG_ERR), Some("disclosure"));
        assert!(be.next().is_none());
    }

    // t44 - the configured value never reaches the log line or the header
    #[test]
    fn t44_value_never_leaks() {
        let secret = "SECRET-TYPO-123";
        let c: crate::generated::config::Config =
            serde_json::from_str(&cfg(secret, FUTURE, FUTURE2, json!({}))).unwrap();
        let errs = crate::phase::Settings::from_config(&c).unwrap_err();
        let line = crate::config_issue_line(&errs, "fail-open");
        assert!(!line.contains(secret), "{line}");
        assert!(line.contains("config_invalid") && line.contains("deprecationAt"));
        let (r, _) = get_with(cfg(secret, FUTURE, FUTURE2, json!({})));
        assert!(!r.header(CFG_ERR).unwrap().contains(secret));
        // also for warnings (an out-of-enum value)
        let c: crate::generated::config::Config =
            serde_json::from_str(&heads_up_with(json!({"protocol": secret}))).unwrap();
        let s = crate::phase::Settings::from_config(&c).unwrap();
        assert!(!crate::config_issue_line(&s.warnings, "normalised").contains(secret));
        assert_eq!(s.protocol, "auto");
    }

    // t45 - issue_fields de-duplicates and keeps order
    #[test]
    fn t45_issue_fields_unique() {
        use crate::phase::{issue_fields, ConfigIssue};
        let v = vec![
            ConfigIssue::new("a", "x"),
            ConfigIssue::new("b", "y"),
            ConfigIssue::new("a", "z"),
        ];
        assert_eq!(issue_fields(&v), "a,b");
    }

    // t46 - brownout duration outside 1..1440 is reported, not silent
    #[test]
    fn t46_brownout_duration_clamp_reported() {
        let c: crate::generated::config::Config = serde_json::from_str(&heads_up_with(json!({
            "brownouts": [{"start": "1980-01-01T00:00:00Z", "durationMinutes": 99999}]
        })))
        .unwrap();
        let s = crate::phase::Settings::from_config(&c).unwrap();
        assert!(s
            .warnings
            .iter()
            .any(|w| w.field == "brownouts[0].durationMinutes"));
    }

    // t47 - an overlong message is cut and reported
    #[test]
    fn t47_long_message_reported() {
        let c: crate::generated::config::Config =
            serde_json::from_str(&heads_up_with(json!({"message": "m".repeat(600)}))).unwrap();
        let s = crate::phase::Settings::from_config(&c).unwrap();
        assert_eq!(s.message.chars().count(), 500);
        assert!(s.warnings.iter().any(|w| w.field == "message"));
    }
}
