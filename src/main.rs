use smeagol::ui::SmeagolApp;

fn main() -> eframe::Result {
    // Install aws-lc-rs as the default rustls CryptoProvider (shared by reqwest & tokio-tungstenite)
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Falha ao inicializar runtime Tokio");

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Smeagol — Cliente de APIs Local (Offline)")
            .with_inner_size([1360.0, 840.0])
            .with_min_inner_size([880.0, 560.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Smeagol",
        native_options,
        Box::new(move |_cc| Ok(Box::new(SmeagolApp::new(runtime)))),
    )
}
