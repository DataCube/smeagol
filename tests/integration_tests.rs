use smeagol::assertions::{evaluate_assertions, lookup_json_path};
use smeagol::exporters::{ExportFormat, export_collection_to_string, export_curl};
use smeagol::http_client::{RequestExecutionContext, execute_http_request};
use smeagol::importers::{
    DetectedFormat, import_collection_from_file, import_collection_from_str, import_curl_command,
};
use smeagol::models::{
    ApiKeyLocation, ApiRequest, Assertion, AssertionKind, AuthConfig, BodyMode, Collection,
    CollectionVariable, EnvVariable, Environment, FormDataField, FormFieldKind, HttpMethod,
    KeyValue, RawContentType,
};
use smeagol::variables::{
    apply_path_params, build_variable_map, extract_path_param_names, interpolate,
    parse_query_params_from_url, rebuild_url_with_query_params,
};
use std::collections::HashMap;
use std::path::Path;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[test]
fn test_openapi_yaml_import_and_roundtrip_export() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/petstore_openapi.yaml");
    let (col, fmt) = import_collection_from_file(&path).expect("should import OpenAPI YAML");
    assert_eq!(fmt, DetectedFormat::OpenApi3);
    assert_eq!(col.name, "Petstore Local API");
    assert_eq!(col.base_url, "http://localhost:8080/api/v1");
    assert!(matches!(col.auth, AuthConfig::Bearer { .. }));

    // Should have Folders "Pets" and "Uploads"
    assert_eq!(col.folders.len(), 2);
    let pets = col.folders.iter().find(|f| f.name == "Pets").unwrap();
    assert_eq!(pets.requests.len(), 5);

    // POST /pets should have synthesized JSON body from $ref #/components/schemas/Pet
    let create_pet = pets
        .requests
        .iter()
        .find(|r| r.method == HttpMethod::Post)
        .unwrap();
    assert_eq!(create_pet.body.mode, BodyMode::Raw);
    assert_eq!(create_pet.body.raw_type, RawContentType::Json);
    let parsed: serde_json::Value = serde_json::from_str(&create_pet.body.raw_content).unwrap();
    assert_eq!(parsed["name"], "Thor");
    assert_eq!(parsed["age"], 3);
    assert_eq!(parsed["vaccinated"], true);

    // Multipart upload endpoint should have File field
    let uploads = col.folders.iter().find(|f| f.name == "Uploads").unwrap();
    let upload_req = &uploads.requests[0];
    assert_eq!(upload_req.body.mode, BodyMode::Multipart);
    assert!(
        upload_req
            .body
            .multipart
            .iter()
            .any(|f| f.key == "file" && f.kind == FormFieldKind::File)
    );

    // Export back to OpenAPI YAML and OpenAPI JSON and re-import both!
    let exported_yaml =
        export_collection_to_string(&col, ExportFormat::OpenApiYaml).expect("export yaml");
    let (reimported_yaml, fmt2) =
        import_collection_from_str(&exported_yaml).expect("reimport yaml");
    assert_eq!(fmt2, DetectedFormat::OpenApi3);
    assert_eq!(reimported_yaml.name, "Petstore Local API");
    assert_eq!(reimported_yaml.all_requests().len(), 6);

    let exported_json =
        export_collection_to_string(&col, ExportFormat::OpenApiJson).expect("export json");
    let (reimported_json, fmt3) =
        import_collection_from_str(&exported_json).expect("reimport json");
    assert_eq!(fmt3, DetectedFormat::OpenApi3);
    assert_eq!(reimported_json.all_requests().len(), 6);
}

#[test]
fn test_openapi_json_and_collection_v2_and_smeagol_native_roundtrips() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/tasks_openapi.json");
    let (col, fmt) = import_collection_from_file(&path).expect("import OpenAPI JSON");
    assert_eq!(fmt, DetectedFormat::OpenApi3);
    assert_eq!(col.all_requests().len(), 3);

    // Collection v2.1 roundtrip
    let cv2_json =
        export_collection_to_string(&col, ExportFormat::CollectionV2Json).expect("export v2");
    let (cv2_col, cv2_fmt) = import_collection_from_str(&cv2_json).expect("reimport v2");
    assert_eq!(cv2_fmt, DetectedFormat::CollectionV2);
    assert_eq!(cv2_col.name, col.name);
    assert_eq!(cv2_col.all_requests().len(), 3);

    // Smeagol native YAML & JSON roundtrip
    let sm_yaml =
        export_collection_to_string(&col, ExportFormat::SmeagolYaml).expect("export smeagol yaml");
    let (sm_col, sm_fmt) = import_collection_from_str(&sm_yaml).expect("reimport smeagol yaml");
    assert_eq!(sm_fmt, DetectedFormat::SmeagolNative);
    assert_eq!(sm_col.all_requests().len(), 3);

    let sm_json =
        export_collection_to_string(&col, ExportFormat::SmeagolJson).expect("export smeagol json");
    let (sm_col2, sm_fmt2) = import_collection_from_str(&sm_json).expect("reimport smeagol json");
    assert_eq!(sm_fmt2, DetectedFormat::SmeagolNative);
    assert_eq!(sm_col2.all_requests().len(), 3);
}

#[test]
fn test_swagger2_yaml_import() {
    let swagger = r#"
swagger: "2.0"
info:
  title: Legacy Swagger API
  version: "1.0"
host: api.legacy.local
basePath: /v2
schemes:
  - http
paths:
  /items/{id}:
    get:
      tags: [Items]
      summary: Get item
      parameters:
        - name: id
          in: path
          required: true
          type: integer
          default: 99
      responses:
        "200":
          description: ok
"#;
    let (col, fmt) = import_collection_from_str(swagger).expect("import swagger 2");
    assert_eq!(fmt, DetectedFormat::Swagger2);
    assert_eq!(col.base_url, "http://api.legacy.local/v2");
    assert_eq!(col.all_requests().len(), 1);
    let (_, req) = col.all_requests()[0];
    assert_eq!(req.path_params.len(), 1);
    assert_eq!(req.path_params[0].key, "id");
    assert_eq!(req.path_params[0].value, "99");
}

#[test]
fn test_curl_import_and_export() {
    let cmd = r#"curl -X POST 'https://api.exemplo.com/v1/users?active=true' \
      -H 'Authorization: Bearer secret123' \
      -H 'X-Custom: ok' \
      -d '{"name":"Maria"}'"#;

    let req = import_curl_command(cmd).expect("import curl");
    assert_eq!(req.method, HttpMethod::Post);
    assert_eq!(req.url, "https://api.exemplo.com/v1/users?active=true");
    assert!(matches!(req.auth, AuthConfig::Bearer { ref token } if token == "secret123"));
    assert_eq!(req.body.mode, BodyMode::Raw);
    assert_eq!(req.body.raw_type, RawContentType::Json);
    assert!(req.body.raw_content.contains("Maria"));

    let generated = export_curl(&req, &HashMap::new(), &AuthConfig::None, &[]);
    assert!(generated.contains("curl -X POST"));
    assert!(generated.contains("Authorization: Bearer secret123"));
    assert!(generated.contains("Maria"));

    // Verify collection-level inherited headers appear in cURL unless overridden
    let generated_with_col = export_curl(
        &req,
        &HashMap::new(),
        &AuthConfig::None,
        &[
            KeyValue::new("X-Tenant", "acme"),
            KeyValue::new("X-Custom", "from-collection"),
        ],
    );
    assert!(generated_with_col.contains("X-Tenant: acme"));
    assert!(!generated_with_col.contains("from-collection"));
    assert!(generated_with_col.contains("X-Custom: ok"));
}

#[test]
fn test_variables_path_and_query_sync() {
    let globals = vec![
        EnvVariable::new("host", "global.local"),
        EnvVariable::new("a", "1"),
    ];
    let mut col = Collection::new("C");
    col.variables = vec![
        CollectionVariable::with_current("host", "col-initial.local", "col-current.local"),
        CollectionVariable::with_current("secret", "", "local-only-secret"),
        CollectionVariable::with_current("fallback", "only-initial", ""),
    ];
    let mut env = Environment::new("Dev");
    env.variables = vec![EnvVariable::new("host", "env.local")];

    // Without active env, collection `current_value` is used (and `value` as fallback when current is empty)
    let col_only = build_variable_map(&globals, Some(&col), None);
    assert_eq!(
        col_only.get("host").map(String::as_str),
        Some("col-current.local")
    );
    assert_eq!(
        col_only.get("secret").map(String::as_str),
        Some("local-only-secret")
    );
    assert_eq!(
        col_only.get("fallback").map(String::as_str),
        Some("only-initial")
    );

    // Verify NO export format leaks `current_value` — only Initial `value` is exported!
    for fmt in ExportFormat::all() {
        let exported = export_collection_to_string(&col, fmt).expect("export");
        assert!(
            !exported.contains("col-current.local"),
            "Export format {:?} leaked current_value!",
            fmt
        );
        assert!(
            !exported.contains("local-only-secret"),
            "Export format {:?} leaked secret current_value!",
            fmt
        );
    }
    let cv2 = export_collection_to_string(&col, ExportFormat::CollectionV2Json).unwrap();
    assert!(cv2.contains("col-initial.local"));
    let sm_yaml = export_collection_to_string(&col, ExportFormat::SmeagolYaml).unwrap();
    assert!(sm_yaml.contains("col-initial.local"));

    let map = build_variable_map(&globals, Some(&col), Some(&env));
    assert_eq!(map.get("host").map(String::as_str), Some("env.local"));
    assert_eq!(map.get("a").map(String::as_str), Some("1"));

    let resolved = interpolate("http://{{host}}/users/{{$uuid}}", &map);
    assert!(resolved.starts_with("http://env.local/users/"));
    assert!(!resolved.contains("{{$uuid}}"));

    let names = extract_path_param_names("http://localhost:8080/users/:userId/posts/{postId}?a=1");
    assert_eq!(names, vec!["userId", "postId"]);

    let substituted = apply_path_params(
        "http://localhost:8080/users/:userId/posts/{postId}?a=1",
        &[KeyValue::new("userId", "7"), KeyValue::new("postId", "42")],
        &map,
    );
    assert_eq!(substituted, "http://localhost:8080/users/7/posts/42?a=1");

    let q = parse_query_params_from_url("http://x.local/test?foo=1&bar=2", &[]);
    assert_eq!(q.len(), 2);
    let rebuilt = rebuild_url_with_query_params("http://x.local/test?old=0", &q);
    assert_eq!(rebuilt, "http://x.local/test?foo=1&bar=2");
}

#[test]
fn test_collection_duplicate_variables_detection() {
    let mut col = Collection::new("VarsTest");
    col.variables = vec![
        CollectionVariable::new("api_url", "https://v1.local"),
        CollectionVariable::new("api_url", "https://v2.local"),
        CollectionVariable::new("token", "abc"),
    ];

    // Newer duplicate (index 1) must be flagged, older (index 0) must NOT
    let dups = col.duplicate_variable_indices();
    assert!(col.has_duplicate_variables());
    assert!(!dups.contains(&0));
    assert!(dups.contains(&1));
    assert!(!dups.contains(&2));

    // Disabling the older variable (index 0) clears the conflict and allows saving!
    col.variables[0].enabled = false;
    assert!(!col.has_duplicate_variables());
    assert!(col.duplicate_variable_indices().is_empty());

    // Re-enabling older and disabling newer also clears the conflict
    col.variables[0].enabled = true;
    col.variables[1].enabled = false;
    assert!(!col.has_duplicate_variables());

    // Recursive folder request count (e.g., parent folder with only nested subfolders)
    let mut veiculos = smeagol::models::Folder::new("veiculos");
    let mut carros = smeagol::models::Folder::new("carros");
    carros.requests.push(ApiRequest::blank());
    carros.requests.push(ApiRequest::blank());
    let mut motos = smeagol::models::Folder::new("motos");
    motos.requests.push(ApiRequest::blank());
    veiculos.folders.push(carros);
    veiculos.folders.push(motos);
    assert_eq!(veiculos.total_request_count(), 3);
}

#[test]
fn test_workspace_open_tabs_persistence_roundtrip() {
    use smeagol::models::{SavedTab, WorkspaceData};
    use smeagol::storage::{load_workspace_from, save_workspace_to};

    let mut ws = WorkspaceData::default();
    assert!(ws.environments.is_empty());
    assert!(ws.active_environment_id.is_none());
    let col_id = ws.collections[0].id;
    let draft_req = ApiRequest::new(
        "Rascunho Local",
        HttpMethod::Post,
        "http://localhost:3000/test",
    );

    ws.open_tabs = vec![
        SavedTab::Collection {
            collection_id: col_id,
        },
        SavedTab::Request {
            collection_id: None,
            request: draft_req.clone(),
            dirty: true,
        },
    ];
    ws.active_tab = 1;
    ws.horizontal_split = true;
    ws.split_fraction = 0.6;

    let tmp_path = std::env::temp_dir().join("smeagol_test_open_tabs_workspace.json");
    save_workspace_to(&ws, &tmp_path).expect("save workspace");
    let loaded = load_workspace_from(&tmp_path).expect("load workspace");
    let _ = std::fs::remove_file(&tmp_path);

    assert_eq!(loaded.open_tabs.len(), 2);
    assert_eq!(loaded.active_tab, 1);
    assert!(loaded.horizontal_split);
    assert!((loaded.split_fraction - 0.6).abs() < 1e-5);
    assert!(matches!(
        &loaded.open_tabs[0],
        SavedTab::Collection { collection_id } if *collection_id == col_id
    ));
    assert!(matches!(
        &loaded.open_tabs[1],
        SavedTab::Request { request, dirty: true, .. } if request.name == "Rascunho Local"
    ));
}

#[test]
fn test_json_tree_folding_and_line_numbers() {
    use smeagol::json_viewer::JsonTreeDoc;
    use std::collections::HashSet;

    let raw = r#"{"a_user":{"name":"Ana","tags":["dev","rust"]},"id":1,"z_empty":{}}"#;
    let doc = JsonTreeDoc::parse(raw).expect("valid JSON");

    // Verify sequential 1-based line numbers
    for (i, line) in doc.lines.iter().enumerate() {
        assert_eq!(line.line_number, i + 1);
    }

    let mut collapsed = HashSet::new();
    let all_visible = doc.visible_line_indices(&collapsed, "");
    assert_eq!(all_visible.len(), doc.total_lines());

    // Find the `"a_user": {` opener and collapse it
    let user_idx = doc
        .lines
        .iter()
        .position(|l| l.key.as_deref() == Some("a_user"))
        .expect("a_user key");
    assert!(doc.lines[user_idx].is_foldable());
    collapsed.insert(user_idx);

    let after_fold = doc.visible_line_indices(&collapsed, "");
    assert!(after_fold.len() < doc.total_lines());
    // Line after collapsed `"a_user"` should jump directly to `"id": 1` preserving its real line number!
    let pos_of_user = after_fold.iter().position(|&i| i == user_idx).unwrap();
    let next_idx = after_fold[pos_of_user + 1];
    assert_eq!(doc.lines[next_idx].key.as_deref(), Some("id"));
    assert_eq!(doc.lines[next_idx].line_number, next_idx + 1);

    // Search should still match `"rust"` inside collapsed subtree!
    let search_hits = doc.visible_line_indices(&collapsed, "rust");
    assert_eq!(search_hits.len(), 1);

    // collapse_nested collapses nested nodes while keeping root open
    doc.collapse_nested(&mut collapsed);
    assert!(!collapsed.contains(&0));
    assert!(collapsed.contains(&user_idx));
}

#[test]
fn test_json_path_and_assertions() {
    let json: serde_json::Value = serde_json::json!({
        "user": { "name": "Frodo", "items": [{ "id": 10 }, { "id": 20 }] }
    });
    assert_eq!(
        lookup_json_path(&json, "user.name"),
        Some(&serde_json::json!("Frodo"))
    );
    assert_eq!(
        lookup_json_path(&json, "$.user.items[1].id"),
        Some(&serde_json::json!(20))
    );
    assert_eq!(
        lookup_json_path(&json, "user.items.0.id"),
        Some(&serde_json::json!(10))
    );
    // Malformed brackets must never panic
    assert_eq!(lookup_json_path(&json, "user.items[0]]"), None);
    assert_eq!(lookup_json_path(&json, "user.items[]"), None);
    assert_eq!(lookup_json_path(&json, "user.items[0"), None);
    assert_eq!(lookup_json_path(&json, "]"), None);
}

/// Spins up a tiny real HTTP/1.1 echo server on 127.0.0.1:0 that echoes method, path, headers, and body as JSON.
async fn spawn_echo_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                let mut header_end = None;
                let mut content_length = 0usize;

                loop {
                    let Ok(n) = socket.read(&mut tmp).await else {
                        return;
                    };
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if header_end.is_none() {
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            header_end = Some(pos + 4);
                            let head_str = String::from_utf8_lossy(&buf[..pos]);
                            for line in head_str.lines().skip(1) {
                                if let Some((k, v)) = line.split_once(':') {
                                    if k.trim().eq_ignore_ascii_case("content-length") {
                                        content_length = v.trim().parse().unwrap_or(0);
                                    }
                                }
                            }
                        }
                    }
                    if let Some(hend) = header_end {
                        if buf.len() >= hend + content_length {
                            break;
                        }
                    }
                }

                let hend = header_end.unwrap_or(buf.len());
                let head_str = String::from_utf8_lossy(&buf[..hend]);
                let body_str = String::from_utf8_lossy(&buf[hend..]).to_string();
                let mut lines = head_str.lines();
                let req_line = lines.next().unwrap_or("");
                let mut parts = req_line.split_whitespace();
                let method = parts.next().unwrap_or("").to_string();
                let target = parts.next().unwrap_or("").to_string();

                let mut headers_map = serde_json::Map::new();
                for line in lines {
                    if let Some((k, v)) = line.split_once(':') {
                        headers_map.insert(
                            k.trim().to_lowercase(),
                            serde_json::Value::String(v.trim().to_string()),
                        );
                    }
                }

                let json_body = serde_json::json!({
                    "method": method,
                    "target": target,
                    "headers": headers_map,
                    "body": body_str
                })
                .to_string();

                let resp = if method == "HEAD" {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nSet-Cookie: sid=abc123; Path=/; HttpOnly\r\nConnection: close\r\n\r\n",
                        json_body.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nSet-Cookie: sid=abc123; Path=/; HttpOnly\r\nConnection: close\r\n\r\n{}",
                        json_body.len(),
                        json_body
                    )
                };
                let _ = socket.write_all(resp.as_bytes()).await;
            });
        }
    });

    format!("http://{addr}")
}

#[tokio::test]
async fn test_all_http_methods_auth_bodies_and_assertions() {
    let base = spawn_echo_server().await;
    let mut vars = HashMap::new();
    vars.insert("baseUrl".to_string(), base.clone());
    vars.insert("tok".to_string(), "my-jwt-token".to_string());

    let ctx = RequestExecutionContext {
        variables: vars.clone(),
        inherited_auth: AuthConfig::None,
        inherited_headers: vec![
            KeyValue::new("X-Collection-Header", "inherited-val"),
            KeyValue::new("X-Override-Me", "from-collection"),
        ],
        cookies: Vec::new(),
    };

    // 1. Test standard & custom HTTP methods
    for method in [
        HttpMethod::Get,
        HttpMethod::Post,
        HttpMethod::Put,
        HttpMethod::Patch,
        HttpMethod::Delete,
        HttpMethod::Head,
        HttpMethod::Options,
        HttpMethod::Trace,
        HttpMethod::Custom("PROPFIND".to_string()),
    ] {
        let mut req = ApiRequest::new("Test", method.clone(), "{{baseUrl}}/echo/:id");
        req.path_params = vec![KeyValue::new("id", "55")];
        req.query_params = vec![KeyValue::new("q", "rust")];
        req.headers
            .push(KeyValue::new("X-Override-Me", "from-request"));
        req.assertions = vec![Assertion::status_200()];

        let resp = execute_http_request(req, ctx.clone())
            .await
            .unwrap_or_else(|e| panic!("Method {} failed: {e}", method.as_str()));
        assert_eq!(resp.status, 200);
        assert_eq!(resp.cookies.len(), 1);
        assert_eq!(resp.cookies[0].name, "sid");
        assert!(resp.assertion_results[0].passed);

        if method != HttpMethod::Head {
            let v: serde_json::Value = serde_json::from_str(&resp.body_text).unwrap();
            assert_eq!(v["method"], method.as_str());
            assert_eq!(v["target"], "/echo/55?q=rust");
            assert_eq!(v["headers"]["x-collection-header"], "inherited-val");
            assert_eq!(v["headers"]["x-override-me"], "from-request");
        }
    }

    // 2. Test GraphQL + Bearer Auth + Assertions
    let mut gql = ApiRequest::new("GQL", HttpMethod::Post, "{{baseUrl}}/graphql");
    gql.auth = AuthConfig::Bearer {
        token: "{{tok}}".to_string(),
    };
    gql.body.mode = BodyMode::GraphQl;
    gql.body.graphql_query = "{ hello }".to_string();
    gql.body.graphql_variables = r#"{"limit": 3}"#.to_string();
    gql.assertions = vec![
        Assertion::status_200(),
        Assertion {
            enabled: true,
            kind: AssertionKind::JsonPathEquals,
            target: "headers.authorization".to_string(),
            expected: "Bearer my-jwt-token".to_string(),
        },
        Assertion {
            enabled: true,
            kind: AssertionKind::BodyContains,
            target: String::new(),
            expected: "{ hello }".to_string(),
        },
    ];
    let resp = execute_http_request(gql, ctx.clone()).await.unwrap();
    assert!(resp.assertion_results.iter().all(|r| r.passed));

    // 3. Test Basic Auth + x-www-form-urlencoded
    let mut form_req = ApiRequest::new("Form", HttpMethod::Post, "{{baseUrl}}/login");
    form_req.auth = AuthConfig::Basic {
        username: "admin".to_string(),
        password: "secret".to_string(),
    };
    form_req.body.mode = BodyMode::UrlEncoded;
    form_req.body.url_encoded = vec![KeyValue::new("user", "ana"), KeyValue::new("role", "dev")];
    let resp = execute_http_request(form_req, ctx.clone()).await.unwrap();
    let v: serde_json::Value = serde_json::from_str(&resp.body_text).unwrap();
    assert!(
        v["headers"]["authorization"]
            .as_str()
            .unwrap()
            .starts_with("Basic ")
    );
    assert_eq!(v["body"], "user=ana&role=dev");

    // 4. Test API Key in Query + Multipart Form Data with real temporary file
    let tmp_file = std::env::temp_dir().join("smeagol_test_upload.txt");
    std::fs::write(&tmp_file, "conteudo-do-arquivo-local").unwrap();

    let mut mp_req = ApiRequest::new("Upload", HttpMethod::Post, "{{baseUrl}}/upload");
    mp_req.auth = AuthConfig::ApiKey {
        key: "api_key".to_string(),
        value: "xyz987".to_string(),
        location: ApiKeyLocation::Query,
    };
    mp_req.body.mode = BodyMode::Multipart;
    mp_req.body.multipart = vec![
        FormDataField::text("title", "Meu arquivo"),
        FormDataField::file("attachment", tmp_file.display().to_string()),
    ];
    let resp = execute_http_request(mp_req, ctx.clone()).await.unwrap();
    let v: serde_json::Value = serde_json::from_str(&resp.body_text).unwrap();
    assert!(v["target"].as_str().unwrap().contains("api_key=xyz987"));
    assert!(
        v["body"]
            .as_str()
            .unwrap()
            .contains("conteudo-do-arquivo-local")
    );
    assert!(v["body"].as_str().unwrap().contains("Meu arquivo"));
    let _ = std::fs::remove_file(&tmp_file);

    // 5. Evaluate assertions directly
    let extra = evaluate_assertions(
        &[Assertion {
            enabled: true,
            kind: AssertionKind::HeaderExists,
            target: "content-type".to_string(),
            expected: String::new(),
        }],
        &resp,
        &vars,
    );
    assert!(extra[0].passed);
}

#[test]
fn test_collection_v2_docs_and_mock_examples_roundtrip_and_codegen() {
    use smeagol::codegen::{CodeLanguage, generate_code_snippet};
    use smeagol::exporters::export_collection_v2_json;
    use smeagol::importers::{DetectedFormat, import_collection_from_str};

    let collection_v2_json = r###"{
      "info": {
        "id": "11111111-2222-3333-4444-555555555555",
        "name": "API Pedidos",
        "description": { "content": "Documentação geral da API", "type": "text/markdown" },
        "schema": "collection/v2.1.0"
      },
      "variable": [
        { "key": "baseUrl", "value": "https://pedidos.exemplo.com" }
      ],
      "item": [
        {
          "name": "Pedidos",
          "description": { "content": "Endpoints de gestão de pedidos" },
          "item": [
            {
              "name": "Consultar Pedido",
              "request": {
                "method": "GET",
                "description": {
                  "content": "## Consultar Pedido\nRetorna detalhes de um pedido.\n- Requer token Bearer",
                  "type": "text/markdown"
                },
                "header": [
                  { "key": "X-Tenant", "value": "acme", "description": "Identificador do tenant" }
                ],
                "url": {
                  "raw": "{{baseUrl}}/v1/orders/:orderId?include=items",
                  "query": [
                    { "key": "include", "value": "items", "description": "Campos expandidos" }
                  ],
                  "variable": [
                    { "key": "orderId", "value": "ord-99", "description": "ID do pedido" }
                  ]
                }
              },
              "response": [
                {
                  "name": "200 OK - Pedido encontrado",
                  "originalRequest": {
                    "method": "GET",
                    "header": [{ "key": "X-Tenant", "value": "acme" }],
                    "url": { "raw": "{{baseUrl}}/v1/orders/ord-99?include=items" }
                  },
                  "status": "OK",
                  "code": 200,
                  "previewLanguage": "json",
                  "header": [
                    { "key": "Content-Type", "value": "application/json" }
                  ],
                  "body": "{\"id\":\"ord-99\",\"total\":149.90,\"status\":\"PAID\"}"
                },
                {
                  "name": "404 Not Found - Pedido inexistente",
                  "status": "Not Found",
                  "code": 404,
                  "body": "{\"error\":\"order_not_found\"}"
                }
              ]
            }
          ]
        }
      ]
    }"###;

    let (col, fmt) = import_collection_from_str(collection_v2_json).expect("v2 import");
    assert_eq!(fmt, DetectedFormat::CollectionV2);
    assert_eq!(col.description, "Documentação geral da API");
    assert_eq!(col.folders.len(), 1);
    assert_eq!(col.folders[0].description, "Endpoints de gestão de pedidos");

    let req = &col.folders[0].requests[0];
    assert!(req.description.contains("Consultar Pedido"));
    assert_eq!(req.examples.len(), 2);
    assert_eq!(req.examples[0].name, "200 OK - Pedido encontrado");
    assert_eq!(req.examples[0].status_code, Some(200));
    assert_eq!(req.examples[0].status_text, "OK");
    assert_eq!(req.examples[0].preview_language, "json");
    assert!(req.examples[0].response_body.contains("PAID"));
    assert_eq!(
        req.examples[0].request_url,
        "{{baseUrl}}/v1/orders/ord-99?include=items"
    );
    assert_eq!(req.examples[1].status_code, Some(404));
    assert_eq!(req.examples[1].preview_language, "json");

    // Round-trip back to Collection v2.1 JSON and re-import
    let exported = export_collection_v2_json(&col).expect("v2 export");
    let (reimported, _) = import_collection_from_str(&exported).expect("reimport");
    let re_req = &reimported.folders[0].requests[0];
    assert_eq!(re_req.description, req.description);
    assert_eq!(re_req.examples.len(), 2);
    assert_eq!(
        re_req.examples[0].response_body,
        req.examples[0].response_body
    );
    assert_eq!(re_req.examples[1].status_code, Some(404));

    // Verify code snippets for requested languages
    let mut vars = std::collections::HashMap::new();
    vars.insert(
        "baseUrl".to_string(),
        "https://pedidos.exemplo.com".to_string(),
    );
    for lang in [
        CodeLanguage::Curl,
        CodeLanguage::Bash,
        CodeLanguage::PythonRequests,
        CodeLanguage::GoNetHttp,
        CodeLanguage::PhpCurl,
    ] {
        let code = generate_code_snippet(lang, req, &vars, &AuthConfig::None, &[], true);
        assert!(
            code.contains("https://pedidos.exemplo.com/v1/orders/ord-99?include=items"),
            "missing resolved URL in {:?}:\n{}",
            lang,
            code
        );
        assert!(
            code.contains("X-Tenant") && code.contains("acme"),
            "missing header in {:?}:\n{}",
            lang,
            code
        );
    }
}
