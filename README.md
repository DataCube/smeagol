<div align="center">

# Smeagol

**A fast, 100% local, offline-first API client built with Rust and `egui`.**  
Full-featured API workbench — zero cloud, zero accounts, zero telemetry.

[![Rust](https://img.shields.io/badge/Rust-2024%20Edition-orange?logo=rust)](https://www.rust-lang.org/)
[![egui](https://img.shields.io/badge/GUI-egui%20%2F%20eframe-56b6c2)](https://github.com/emilk/egui)
[![Offline First](https://img.shields.io/badge/Cloud-None%20(100%25%20Local)-49cc90)](#why-smeagol)

**English** · [Português (BR)](README.pt-BR.md)

</div>

---

## Why Smeagol?

Modern API clients increasingly lock collections behind cloud accounts, sync limits, and heavy Electron memory footprints. **Smeagol** keeps everything strictly on your machine in a single native Rust binary:

- **100% Local & Private** — Collections, environments, secrets, cookies, history, and open tabs are stored locally at `~/.local/share/smeagol/workspace.json` using atomic writes with strict `0600` owner-only permissions on Unix.
- **Native Performance** — Built on `eframe`/`egui` + `tokio` + `reqwest` with HTTP keep-alive connection pooling and virtualized UI rendering.
- **Open Standards First** — Seamless import and export for **OpenAPI 3.0/3.1 (YAML & JSON)**, **Swagger 2.0**, **Collection v2.1 (JSON)**, **Smeagol Native (YAML/JSON)**, and **cURL**.
- **Automatic i18n** — Defaults to **English** and automatically switches to **Portuguese (Brazil)** when the OS locale is `pt`/`pt-BR`, with manual override in **Settings**.

---

## Features

### All Request Types
- **HTTP / HTTPS**: `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD`, `OPTIONS`, `TRACE`, plus **custom HTTP methods** (`PROPFIND`, `MKCOL`, `PURGE`, etc.).
- **GraphQL**: Dedicated Query editor + JSON Variables editor with automatic payload formatting.
- **WebSocket (`ws://` / `wss://`)**: Live connect/disconnect, custom headers, outgoing text/JSON composer, and real-time message log.

### Local-First Workspace
- **Collections, Nested Folders & Saved Examples (`e.g.`)**: Right-click context menus, clickable breadcrumbs (`Collection > Folder > Request`), recursive endpoint counts, saved mock responses under each request with dedicated example tabs, and instant search.
- **Collection Configuration Tab**: Click any collection name to configure **Overview (`baseUrl`)**, **Default Auth** (with *"Apply Inherit to All"*), **Inherited Headers**, and **Collection Variables** with **Initial Value (exported)** vs **Current Value (local-only, never exported)** + duplicate active variable detection.
- **Right Documentation & Code Generator Drawer**: View/edit request Markdown documentation and saved examples, or generate ready-to-paste code snippets in **cURL, Bash, Python, Go, PHP, JavaScript, Node.js, Rust, Java, C#, HTTPie, and Raw HTTP**.
- **Multi-Tab Workflow & Session Persistence**: Open multiple Request, Collection, and Example tabs simultaneously, drag the vertical/horizontal splitter freely, and reopen Smeagol with all open tabs, unsaved drafts, and split layout restored (`Ctrl+Shift+T` reopens closed tabs).

### Request Builder & Response Viewer
- **Params**: Query parameters bidirectionally synced with the URL + auto-detected path variables (`:id` and `{id}`).
- **Auth**: No Auth, Inherit from Collection, Bearer Token, Basic Auth, API Key (Header or Query), and OAuth 2.0.
- **Body**: `None`, `Raw` (syntax-highlighted JSON + *Format JSON*, XML, HTML, JS, Text), `x-www-form-urlencoded`, `multipart/form-data` (text + file uploads), `Binary`, and `GraphQL`.
- **Environments & Globals**: `{{variable}}` interpolation (`Globals < Collection < Active Environment`) plus built-in dynamic variables (`{{$uuid}}`, `{{$timestamp}}`, `{{$isoTimestamp}}`, `{{$randomInt}}`).
- **Offline Assertions (Tests)**: Validate status code, 2xx range, response time, headers, body text, and JSON paths (`data.user.id`, `$.items[0].name`).
- **Foldable JSON Response Viewer**: Virtualized (`show_rows`) syntax-highlighted JSON with real line numbers, collapse/expand toggles (`▾`/`▸`), *Expand All / Collapse*, live line filtering, copy & save-to-file icon actions, Headers, Cookies, and Test Results tabs.
- **Per-Request Settings**: Timeout, redirect control, SSL/TLS verification toggle (for local self-signed certs), Cookie Jar toggle, and HTTP/HTTPS/SOCKS proxy.

### Built-in Load / Stress Testing
Click **`Carga`** on any HTTP request tab to run high-concurrency load tests directly against your endpoints:
- Presets up to **10,000 requests / 500 concurrent** (customizable up to 100,000 requests).
- Live progress bar, real-time `req/s`, cancellation support, latency percentiles (**Min / Avg / p50 / p90 / p95 / p99 / Max**), HTTP status code breakdown, and a visual latency distribution histogram.

### Import & Export
| Format | Import | Export |
| :--- | :---: | :---: |
| **OpenAPI 3.0 / 3.1 (YAML & JSON)** | ✅ (with `$ref`, tags, auth & schema examples) | ✅ (OpenAPI 3.0.3 YAML & JSON) |
| **Swagger 2.0 (YAML & JSON)** | ✅ | — |
| **Collection v2.1 (JSON)** | ✅ | ✅ |
| **Smeagol Native (YAML & JSON)** | ✅ | ✅ (strips local `current_value`) |
| **cURL Command** | ✅ | ✅ |

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + Enter` | Send active HTTP request / connect WebSocket |
| `Ctrl + S` | Save active request or collection |
| `Ctrl + T` | Open a new request tab |
| `Ctrl + W` | Close active tab |
| `Ctrl + Shift + T` | Reopen last closed tab |

---

## Getting Started

### Prerequisites
- **Rust** toolchain (`1.95+` recommended, edition `2024`)
- On Linux: standard X11 or Wayland desktop libraries (uses `eframe` with `glow`/OpenGL and `rustls` — no OpenSSL dev headers required).

### Run
```bash
git clone https://github.com/datacube/smeagol.git
cd smeagol
cargo run --release
```

### Sample OpenAPI Specs
Try importing the included example files right away via **Importar**:
- [`examples/petstore_openapi.yaml`](examples/petstore_openapi.yaml) — OpenAPI 3.0.3 YAML (with `$ref`, Bearer auth, tags, and multipart upload)
- [`examples/tasks_openapi.json`](examples/tasks_openapi.json) — OpenAPI 3.0.3 JSON

### Run Tests & Performance Benchmarks
```bash
# Integration test suite (OpenAPI, Swagger, Collection v2.1, cURL, real local HTTP echo server)
cargo test --test integration_tests

# Heavy load & stress benchmark suite (1,000 concurrent GETs, 10,000 POSTs, 130k-line JSON, 500-route OpenAPI)
cargo test --release --test perf_benchmark -- --nocapture
```

---

## Project Structure

```text
src/
├── main.rs                # Entry point, Tokio runtime, rustls setup, eframe launch
├── lib.rs                 # Library exports
├── models.rs              # Collections, Folders, Requests, Variables, Tabs, WorkspaceData
├── variables.rs           # {{variable}} interpolation, dynamic vars, query/path param sync
├── storage.rs             # Atomic local JSON persistence (~/.local/share/smeagol/)
├── http_client.rs         # Async reqwest engine with keep-alive Client pooling
├── websocket_client.rs    # Async tokio-tungstenite WebSocket client
├── load_test.rs           # High-concurrency load testing engine & percentiles
├── assertions.rs          # Offline response assertions engine
├── codegen.rs             # Multi-language code snippet generator (cURL, Bash, Python, Go, PHP, etc.)
├── i18n.rs                # Internationalization (EN default + automatic OS locale detection)
├── importers.rs           # OpenAPI 3.x, Swagger 2.0, Collection v2.1, Smeagol, cURL importers
├── exporters.rs           # OpenAPI 3.0.3 (YAML/JSON), Collection v2.1, Smeagol, cURL exporters
├── json_viewer.rs         # Flat line-indexed foldable JSON document model
├── syntax.rs              # JSON syntax highlighting & formatting helpers
└── ui/
    ├── mod.rs             # Main SmeagolApp, tab strip, resizable splitters, shortcuts
    ├── theme.rs           # Dark & Light design system (Palette, typography, spacing)
    ├── widgets.rs         # Custom pills, underline tabs, vector icons, responsive tables
    ├── sidebar.rs         # Collections tree (with saved examples), History, Cookie Jar
    ├── collection_panel.rs# Collection config tab (Overview/Auth/Headers/Vars)
    ├── example_panel.rs   # Dedicated saved response / mock example viewer & editor tab
    ├── right_panel.rs     # Right drawer for request documentation and code snippet generation
    ├── request_panel.rs   # Request composer, breadcrumb, Params, Auth, Headers, Body, Tests, Settings
    ├── response_panel.rs  # Foldable line-numbered JSON/Raw viewer, Headers, Cookies, Tests
    ├── websocket_panel.rs # Live WebSocket messaging panel
    ├── load_test_modal.rs # Interactive Load / Stress Test dashboard
    └── modals.rs          # Import, Export, Environments, Settings, Save, and About dialogs
```

---

## License

This project is open source — feel free to adapt or license under MIT / Apache-2.0 for your repository.
