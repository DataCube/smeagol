use smeagol::i18n::{set_active_language, tr};
use smeagol::storage::load_workspace;
use smeagol::ui::SmeagolApp;
use std::sync::Arc;

const APP_ICON_PNG: &[u8] = include_bytes!("../assets/smeagol.png");

fn main() -> eframe::Result {
    // Install aws-lc-rs as the default rustls CryptoProvider (shared by reqwest & tokio-tungstenite)
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    // Initialize language before creating the native window so the window title matches immediately
    let initial_lang = load_workspace().language.resolve();
    set_active_language(initial_lang);

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Failed to initialize Tokio runtime");

    let mut viewport = egui::ViewportBuilder::default()
        .with_app_id("smeagol")
        .with_title(tr(
            "Smeagol — Local API Client (Offline)",
            "Smeagol — Cliente de APIs Local (Offline)",
        ))
        .with_inner_size([1360.0, 840.0])
        .with_min_inner_size([880.0, 560.0]);

    if let Ok(icon) = eframe::icon_data::from_png_bytes(APP_ICON_PNG) {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Smeagol",
        native_options,
        Box::new(move |_cc| Ok(Box::new(SmeagolApp::new(runtime)))),
    )
}
