use smeagol::exporters::{ExportFormat, export_collection_to_string};
use smeagol::http_client::RequestExecutionContext;
use smeagol::importers::import_collection_from_str;
use smeagol::json_viewer::JsonTreeDoc;
use smeagol::load_test::{LoadTestConfig, run_load_test};
use smeagol::models::{
    ApiRequest, Assertion, AuthConfig, BodyMode, Collection, Folder, HttpMethod, KeyValue,
    RawContentType,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// High-throughput HTTP/1.1 Keep-Alive local server for realistic load testing.
async fn spawn_keepalive_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let body = r#"{"status":"ok","service":"smeagol-bench","items":[1,2,3,4,5],"latency_target":"sub-ms"}"#;
    let response_bytes: Arc<Vec<u8>> = Arc::new(
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{}",
            body.len(),
            body
        )
        .into_bytes(),
    );

    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let _ = socket.set_nodelay(true);
            let resp = response_bytes.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let mut pending = Vec::with_capacity(8192);
                loop {
                    let n = match socket.read(&mut buf).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => n,
                    };
                    pending.extend_from_slice(&buf[..n]);

                    loop {
                        let Some(pos) = pending.windows(4).position(|w| w == b"\r\n\r\n") else {
                            break;
                        };
                        let head_end = pos + 4;
                        let head = String::from_utf8_lossy(&pending[..pos]);
                        let mut content_len = 0usize;
                        for line in head.lines().skip(1) {
                            if let Some((k, v)) = line.split_once(':') {
                                if k.trim().eq_ignore_ascii_case("content-length") {
                                    content_len = v.trim().parse().unwrap_or(0);
                                }
                            }
                        }
                        if pending.len() < head_end + content_len {
                            break;
                        }
                        pending.drain(0..head_end + content_len);
                        if socket.write_all(&resp).await.is_err() {
                            return;
                        }
                    }
                }
            });
        }
    });

    format!("http://{addr}")
}

#[tokio::test]
async fn perf_suite_load_and_stress_benchmarks() {
    let base = spawn_keepalive_server().await;
    let mut vars = HashMap::new();
    vars.insert("baseUrl".to_string(), base);
    vars.insert("token".to_string(), "bench-jwt-token".to_string());

    let ctx = RequestExecutionContext {
        variables: vars,
        inherited_auth: AuthConfig::Bearer {
            token: "{{token}}".to_string(),
        },
        inherited_headers: vec![KeyValue::new("X-Benchmark", "smeagol")],
        cookies: Vec::new(),
    };

    // ------------------------------------------------------------------------
    // 1) 1.000 consultas concorrentes (1.000 req / 200 simultâneas — cabe folgado no ulimit -n 1024)
    // ------------------------------------------------------------------------
    let mut get_req = ApiRequest::new("Bench GET", HttpMethod::Get, "{{baseUrl}}/api/items?page=1");
    get_req.auth = AuthConfig::Inherit;
    get_req.assertions = vec![Assertion::status_200()];

    let r1 = run_load_test(
        get_req,
        ctx.clone(),
        LoadTestConfig {
            total_requests: 1_000,
            concurrency: 200,
        },
        Arc::new(AtomicBool::new(false)),
        None,
        None,
    )
    .await
    .expect("1000 concurrent load test");

    println!("\n=== [1] CARGA 1.000 CONSULTAS (1.000 req / 200 simultâneas) ===");
    println!(
        "Concluídas: {}/{} | 2xx: {} | Erros rede: {} | Tempo total: {} ms | Throughput: {:.1} req/s ({:.2} MB/s)",
        r1.completed,
        r1.total_requested,
        r1.succeeded_2xx_3xx,
        r1.network_errors,
        r1.total_duration_ms,
        r1.requests_per_sec,
        r1.mb_per_sec
    );
    println!(
        "Latência (ms) -> min: {:.2} | avg: {:.2} | p50: {:.2} | p90: {:.2} | p95: {:.2} | p99: {:.2} | max: {:.2}",
        r1.min_ms, r1.avg_ms, r1.p50_ms, r1.p90_ms, r1.p95_ms, r1.p99_ms, r1.max_ms
    );
    if !r1.error_counts.is_empty() {
        println!("Erros: {:?}", r1.error_counts);
    }
    assert_eq!(r1.succeeded_2xx_3xx, 1_000);
    assert_eq!(r1.network_errors, 0);

    // ------------------------------------------------------------------------
    // 2) Stress pesado: 10.000 POST JSON com 250 concorrentes + Auth + Asserções
    // ------------------------------------------------------------------------
    let mut post_req = ApiRequest::new("Bench POST", HttpMethod::Post, "{{baseUrl}}/api/orders");
    post_req.auth = AuthConfig::Inherit;
    post_req.body.mode = BodyMode::Raw;
    post_req.body.raw_type = RawContentType::Json;
    post_req.body.raw_content =
        r#"{"customer":"teste","items":[{"sku":"A1","qty":3},{"sku":"B2","qty":1}]}"#.to_string();
    post_req.assertions = vec![Assertion::status_200()];

    let r2 = run_load_test(
        post_req,
        ctx.clone(),
        LoadTestConfig {
            total_requests: 10_000,
            concurrency: 250,
        },
        Arc::new(AtomicBool::new(false)),
        None,
        None,
    )
    .await
    .expect("10000 stress test");

    println!("\n=== [2] STRESS 10.000 POST JSON (10.000 req / 250 conc + Auth + Asserções) ===");
    println!(
        "Concluídas: {}/{} | 2xx: {} | Erros rede: {} | Tempo total: {} ms | Throughput: {:.1} req/s ({:.2} MB/s)",
        r2.completed,
        r2.total_requested,
        r2.succeeded_2xx_3xx,
        r2.network_errors,
        r2.total_duration_ms,
        r2.requests_per_sec,
        r2.mb_per_sec
    );
    println!(
        "Latência (ms) -> min: {:.2} | avg: {:.2} | p50: {:.2} | p90: {:.2} | p95: {:.2} | p99: {:.2} | max: {:.2}",
        r2.min_ms, r2.avg_ms, r2.p50_ms, r2.p90_ms, r2.p95_ms, r2.p99_ms, r2.max_ms
    );
    assert_eq!(r2.succeeded_2xx_3xx, 10_000);
    assert_eq!(r2.network_errors, 0);

    // ------------------------------------------------------------------------
    // 3) JSON gigante (~100.000 linhas): parse + folding + busca
    // ------------------------------------------------------------------------
    let items: Vec<serde_json::Value> = (0..10_000)
        .map(|i| {
            serde_json::json!({
                "id": i,
                "name": format!("Veiculo-{i}"),
                "active": i % 2 == 0,
                "meta": { "plate": format!("ABC-{i:04}"), "year": 2020 + (i % 7) },
                "tags": ["local", "bench"]
            })
        })
        .collect();
    let big_json =
        serde_json::to_string(&serde_json::json!({ "total": items.len(), "data": items })).unwrap();
    let t_parse = Instant::now();
    let doc = JsonTreeDoc::parse(&big_json).expect("parse big json");
    let parse_ms = t_parse.elapsed().as_secs_f64() * 1000.0;

    let mut collapsed = HashSet::new();
    let t_fold = Instant::now();
    doc.collapse_nested(&mut collapsed);
    let visible_folded = doc.visible_line_indices(&collapsed, "");
    let fold_ms = t_fold.elapsed().as_secs_f64() * 1000.0;

    let t_search = Instant::now();
    let search_hits = doc.visible_line_indices(&collapsed, "ABC-9999");
    let search_ms = t_search.elapsed().as_secs_f64() * 1000.0;

    println!(
        "\n=== [3] JSON GIGANTE ({:.2} MB / {} linhas) ===",
        big_json.len() as f64 / (1024.0 * 1024.0),
        doc.total_lines()
    );
    println!(
        "Parse + Index: {:.2} ms | Recolher tudo + filtrar visíveis ({} linhas visíveis): {:.2} ms | Busca em {} linhas ({} match): {:.2} ms",
        parse_ms,
        visible_folded.len(),
        fold_ms,
        doc.total_lines(),
        search_hits.len(),
        search_ms
    );
    assert!(doc.total_lines() > 100_000);
    assert_eq!(search_hits.len(), 1);

    // ------------------------------------------------------------------------
    // 4) OpenAPI gigante (500 endpoints): Export YAML + JSON e Re-import
    // ------------------------------------------------------------------------
    let mut big_col = Collection::new("Mega API 500 Rotas");
    big_col.base_url = "https://api.mega.local/v1".to_string();
    for g in 0..25 {
        let mut folder = Folder::new(format!("Modulo_{g:02}"));
        for e in 0..20 {
            let method = match e % 4 {
                0 => HttpMethod::Get,
                1 => HttpMethod::Post,
                2 => HttpMethod::Put,
                _ => HttpMethod::Delete,
            };
            let mut req = ApiRequest::new(
                format!("Op_{g}_{e}"),
                method,
                format!("{{{{baseUrl}}}}/mod{g}/res{e}/:id"),
            );
            req.path_params = vec![KeyValue::new("id", "1")];
            if req.method == HttpMethod::Post || req.method == HttpMethod::Put {
                req.body.mode = BodyMode::Raw;
                req.body.raw_type = RawContentType::Json;
                req.body.raw_content = r#"{"name":"item","value":42}"#.to_string();
            }
            folder.requests.push(req);
        }
        big_col.folders.push(folder);
    }

    let t_exp_json = Instant::now();
    let oa_json = export_collection_to_string(&big_col, ExportFormat::OpenApiJson).unwrap();
    let exp_json_ms = t_exp_json.elapsed().as_secs_f64() * 1000.0;

    let t_exp_yaml = Instant::now();
    let oa_yaml = export_collection_to_string(&big_col, ExportFormat::OpenApiYaml).unwrap();
    let exp_yaml_ms = t_exp_yaml.elapsed().as_secs_f64() * 1000.0;

    let t_imp_yaml = Instant::now();
    let (reimp, _) = import_collection_from_str(&oa_yaml).unwrap();
    let imp_yaml_ms = t_imp_yaml.elapsed().as_secs_f64() * 1000.0;

    println!("\n=== [4] OPENAPI 500 ENDPOINTS ===");
    println!(
        "Export JSON ({} KB): {:.2} ms | Export YAML ({} KB): {:.2} ms | Import YAML ({} rotas): {:.2} ms",
        oa_json.len() / 1024,
        exp_json_ms,
        oa_yaml.len() / 1024,
        exp_yaml_ms,
        reimp.all_requests().len(),
        imp_yaml_ms
    );
    assert_eq!(reimp.all_requests().len(), 500);
}
