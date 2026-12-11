<div align="center">

# Smeagol

**Cliente de APIs rápido e 100% local/offline desenvolvido em Rust + `egui`.**  
Ambiente completo de APIs — sem nuvem, sem conta e sem telemetria.

[![Rust](https://img.shields.io/badge/Rust-Edition%202024-orange?logo=rust)](https://www.rust-lang.org/)
[![egui](https://img.shields.io/badge/GUI-egui%20%2F%20eframe-56b6c2)](https://github.com/emilk/egui)
[![100% Local](https://img.shields.io/badge/Nuvem-Zero%20(100%25%20Local)-49cc90)](#por-que-o-smeagol)

[English](README.md) · **Português (BR)**

</div>

---

## Por que o Smeagol?

Clientes de API modernos exigem login obrigatório, sincronizam segredos na nuvem e consomem centenas de MB de RAM com Electron. O **Smeagol** roda nativamente em **Rust**, mantendo tudo exclusivamente na sua máquina:

- **100% Local e Privado** — Coleções, ambientes, variáveis, cookies, histórico e abas abertas ficam salvos localmente em `~/.local/share/smeagol/workspace.json` com gravação atômica e permissões restritas (`0600`) no Unix.
- **Performance Nativa** — Construído com `eframe`/`egui` + `tokio` + `reqwest`, com pool de conexões HTTP Keep-Alive e renderização virtualizada para JSONs gigantes.
- **Padrões Abertos** — Importação e exportação completas de **OpenAPI 3.0/3.1 (YAML e JSON)**, **Swagger 2.0**, **Collection v2.1 (JSON)**, **Smeagol Nativo (YAML/JSON)** e **cURL**.
- **Idioma Automático** — Padrão em **Inglês**, alternando automaticamente para **Português (Brasil)** conforme o sistema operacional (com opção manual em **Configurações**).

---

## Funcionalidades

### Todos os Tipos de Requisições
- **HTTP / HTTPS**: `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD`, `OPTIONS`, `TRACE` e **métodos HTTP customizados** (`PROPFIND`, `MKCOL`, `PURGE`, etc.).
- **GraphQL**: Editor dedicado para Query + Variáveis JSON com montagem automática do payload.
- **WebSocket (`ws://` / `wss://`)**: Conexão ao vivo, headers customizados, envio de mensagens texto/JSON e log em tempo real.

### Workspace Local-First
- **Coleções e Pastas Aninhadas**: Menus de contexto no botão direito, contagem recursiva de endpoints em subpastas, clique direto nos galhos para expandir/recolher, importação já minimizada e busca que abre automaticamente direto nos endpoints encontrados.
- **Tela de Configuração da Coleção**: Clique no nome de qualquer coleção para abrir uma aba dedicada com **Visão Geral (`baseUrl`)**, **Auth Padrão** (com botão *"Aplicar 'Herdar da Coleção' em todas"*), **Headers Herdados** e **Variáveis da Coleção** com **Valor (Exportado)** vs **Valor Corrente (Local — nunca exportado)** + detecção visual em amarelo (`!`) de variáveis duplicadas ativas.
- **Múltiplas Abas e Persistência de Sessão**: Trabalhe com várias abas de Requisições e Coleções, redimensione livremente o divisor (Empilhado ou Lado a Lado) e reabra o programa exatamente com as mesmas abas, rascunhos não salvos e layout (`Ctrl+Shift+T` reabre abas fechadas).

### Construtor de Requisições e Visualizador de Respostas
- **Params**: Parâmetros de Query sincronizados bidirecionalmente com a URL + variáveis de Path (`:id` e `{id}`).
- **Auth**: Sem Autenticação, Herdar da Coleção, Bearer Token, Basic Auth, API Key (Header ou Query) e OAuth 2.0.
- **Body**: `Nenhum`, `Raw` (JSON com syntax highlight + *Formatar JSON*, XML, HTML, JS, Texto), `x-www-form-urlencoded`, `form-data` (texto + upload de arquivos), `Binário` e `GraphQL`.
- **Ambientes e Variáveis Globais**: Interpolação `{{variavel}}` (`Globais < Coleção < Ambiente ativo`) e variáveis dinâmicas embutidas (`{{$uuid}}`, `{{$timestamp}}`, `{{$isoTimestamp}}`, `{{$randomInt}}`).
- **Testes / Asserções Offline**: Valide status, faixa 2xx, tempo de resposta, headers, texto no corpo e caminhos JSON (`data.user.id`, `$.items[0].name`).
- **Visualizador JSON Dobrável com Numeração de Linhas**: Renderização virtualizada (`show_rows`) com numeração real de linhas, botões `▾`/`▸` para recolher/expandir objetos e arrays, *Expandir / Recolher*, busca de linhas, ícones de Copiar e Salvar em arquivo, abas de Headers, Cookies e Testes.
- **Configurações por Requisição**: Timeout, redirecionamentos, verificação SSL/TLS (desativável para certificados locais autoassinados), Cookie Jar e proxy HTTP/HTTPS/SOCKS.

### Teste de Carga / Performance Integrado
Clique em **`Carga`** em qualquer aba HTTP para disparar testes de stress diretamente na API:
- Presets até **10.000 requisições / 500 simultâneas** (configurável até 100.000 requisições).
- Barra de progresso ao vivo, `req/s` em tempo real, cancelamento imediato, percentis de latência (**Mín / Média / p50 / p90 / p95 / p99 / Máx**), distribuição de Status HTTP e histograma visual de latência.

### Importação e Exportação
| Formato | Importar | Exportar |
| :--- | :---: | :---: |
| **OpenAPI 3.0 / 3.1 (YAML e JSON)** | ✅ (resolve `$ref`, tags, auth e gera exemplos de schema) | ✅ (OpenAPI 3.0.3 YAML e JSON) |
| **Swagger 2.0 (YAML e JSON)** | ✅ | — |
| **Collection v2.1 (JSON)** | ✅ | ✅ |
| **Smeagol Nativo (YAML e JSON)** | ✅ | ✅ (omite `current_value` local) |
| **Comando cURL** | ✅ | ✅ |

---

## Atalhos de Teclado

| Atalho | Ação |
| :--- | :--- |
| `Ctrl + Enter` | Enviar requisição ativa / conectar WebSocket |
| `Ctrl + S` | Salvar requisição ou coleção ativa |
| `Ctrl + T` | Abrir nova aba |
| `Ctrl + W` | Fechar aba ativa |
| `Ctrl + Shift + T` | Reabrir última aba fechada |

---

## Como Executar

### Pré-requisitos
- Toolchain **Rust** (`1.95+` recomendada, edition `2024`)
- No Linux: bibliotecas padrão de desktop X11 ou Wayland (usa `eframe` com `glow`/OpenGL e `rustls` — não precisa de headers do OpenSSL).

### Rodar o aplicativo
```bash
git clone https://github.com/datacube/smeagol.git
cd smeagol
cargo run --release
```

### Exemplos OpenAPI incluídos
Teste a importação imediatamente pelo botão **Importar** usando os arquivos em `examples/`:
- [`examples/petstore_openapi.yaml`](examples/petstore_openapi.yaml) — OpenAPI 3.0.3 em YAML (com `$ref`, Bearer Auth, tags e upload multipart)
- [`examples/tasks_openapi.json`](examples/tasks_openapi.json) — OpenAPI 3.0.3 em JSON

### Rodar Testes e Benchmarks de Performance
```bash
# Testes de integração (OpenAPI, Swagger, Collection v2.1, cURL e servidor HTTP local real)
cargo test --test integration_tests

# Bateria de benchmark pesado (1.000 GETs, 10.000 POSTs, JSON de 130 mil linhas, OpenAPI com 500 rotas)
cargo test --release --test perf_benchmark -- --nocapture
```

---

## Estrutura do Projeto

```text
src/
├── main.rs                # Ponto de entrada, runtime Tokio, rustls e inicialização eframe
├── lib.rs                 # Exportação dos módulos
├── models.rs              # Coleções, Pastas, Requisições, Variáveis, Abas, WorkspaceData
├── variables.rs           # Interpolação {{variavel}}, vars dinâmicas, sync query/path
├── storage.rs             # Persistência local atômica (~/.local/share/smeagol/)
├── http_client.rs         # Motor HTTP assíncrono reqwest com pool Keep-Alive
├── websocket_client.rs    # Cliente WebSocket assíncrono tokio-tungstenite
├── load_test.rs           # Motor de teste de carga concorrente e cálculo de percentis
├── assertions.rs          # Motor de asserções / testes offline
├── importers.rs           # Importadores OpenAPI 3.x, Swagger 2.0, Collection v2.1, Smeagol e cURL
├── exporters.rs           # Exportadores OpenAPI 3.0.3 (YAML/JSON), Collection v2.1, Smeagol e cURL
├── json_viewer.rs         # Modelo indexado por linha para JSON dobrável
├── syntax.rs              # Syntax highlight e formatação JSON
└── ui/
    ├── mod.rs             # SmeagolApp principal, barra de abas, divisores arrastáveis, atalhos
    ├── theme.rs           # Design System Dark/Light (Palette, tipografia, espaçamentos)
    ├── widgets.rs         # Pills, abas sublinhadas, ícones vetoriais e tabelas responsivas
    ├── sidebar.rs         # Árvore de Coleções, Histórico e Cookie Jar
    ├── collection_panel.rs# Aba de configuração da Coleção (Visão Geral/Auth/Headers/Vars)
    ├── request_panel.rs   # Construtor de requisições (Params, Auth, Headers, Body, Testes, Config)
    ├── response_panel.rs  # Visualizador dobrável com numeração de linhas, Headers, Cookies, Testes
    ├── websocket_panel.rs # Painel WebSocket ao vivo
    ├── load_test_modal.rs # Dashboard interativo de Teste de Carga / Performance
    └── modals.rs          # Modais de Importar, Exportar, Ambientes, cURL, Salvar e Sobre
```

---

## Licença

Projeto de código aberto — fique à vontade para publicar no GitHub sob licença MIT / Apache-2.0.
