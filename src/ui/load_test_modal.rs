use crate::i18n::tr;
use crate::load_test::{LoadTestConfig, LoadTestEvent, LoadTestProgress, LoadTestReport};
use crate::syntax::format_bytes;
use crate::ui::theme::{
    ACCENT_ORANGE, DANGER_RED, Palette, SUCCESS_GREEN, WARN_AMBER, status_color,
};
use crate::ui::widgets::{badge_pill, surface_card};
use egui::{Color32, Context, CornerRadius, Margin, RichText, Sense, Ui, vec2};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc as std_mpsc;

pub struct LoadTestModalState {
    pub open: bool,
    pub target_label: String,
    pub total_requests: usize,
    pub concurrency: usize,
    pub running: bool,
    pub progress: Option<LoadTestProgress>,
    pub report: Option<LoadTestReport>,
    pub error: Option<String>,
    pub cancel_flag: Option<Arc<AtomicBool>>,
    pub event_rx: Option<std_mpsc::Receiver<LoadTestEvent>>,
}

impl Default for LoadTestModalState {
    fn default() -> Self {
        let cfg = LoadTestConfig::default();
        Self {
            open: false,
            target_label: String::new(),
            total_requests: cfg.total_requests,
            concurrency: cfg.concurrency,
            running: false,
            progress: None,
            report: None,
            error: None,
            cancel_flag: None,
            event_rx: None,
        }
    }
}

impl LoadTestModalState {
    pub fn poll(&mut self) {
        let mut finished = false;
        if let Some(rx) = &self.event_rx {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    LoadTestEvent::Progress(p) => {
                        self.progress = Some(p);
                    }
                    LoadTestEvent::Finished(rep) => {
                        self.report = Some(rep);
                        self.running = false;
                        finished = true;
                    }
                    LoadTestEvent::Failed(e) => {
                        self.error = Some(e);
                        self.running = false;
                        finished = true;
                    }
                }
            }
        }
        if finished {
            self.event_rx = None;
            self.cancel_flag = None;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadTestModalAction {
    None,
    Start,
    Cancel,
}

pub fn show_load_test_modal(
    ctx: &Context,
    state: &mut LoadTestModalState,
    palette: Palette,
) -> LoadTestModalAction {
    if !state.open {
        return LoadTestModalAction::None;
    }

    let mut action = LoadTestModalAction::None;
    let mut is_open = state.open;

    egui::Window::new(tr(
        "Load / Performance Test",
        "Teste de Carga / Performance",
    ))
    .open(&mut is_open)
    .default_size([720.0, 560.0])
    .resizable(true)
    .show(ctx, |ui| {
        // Target banner
        surface_card(palette)
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tr("TARGET:", "ALVO:"))
                            .size(10.5)
                            .strong()
                            .color(palette.text_muted),
                    );
                    ui.label(
                        RichText::new(&state.target_label)
                            .monospace()
                            .strong()
                            .color(palette.text_primary),
                    );
                });
            });

        ui.add_space(8.0);

        // Config controls + presets
        surface_card(palette).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(tr("Total requests:", "Total de requisições:"))
                        .color(palette.text_secondary),
                );
                ui.add_enabled(
                    !state.running,
                    egui::DragValue::new(&mut state.total_requests)
                        .range(1..=100_000)
                        .speed(50),
                );

                ui.separator();

                ui.label(
                    RichText::new(tr(
                        "Concurrent (concurrency):",
                        "Simultâneas (concorrência):",
                    ))
                    .color(palette.text_secondary),
                );
                ui.add_enabled(
                    !state.running,
                    egui::DragValue::new(&mut state.concurrency)
                        .range(1..=2_000)
                        .speed(10),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if state.running {
                        let cancel_btn = egui::Button::new(
                            RichText::new(tr("Stop", "Parar"))
                                .color(Color32::WHITE)
                                .strong(),
                        )
                        .fill(DANGER_RED);
                        if ui.add(cancel_btn).clicked() {
                            if let Some(flag) = &state.cancel_flag {
                                flag.store(true, Ordering::Relaxed);
                            }
                            action = LoadTestModalAction::Cancel;
                        }
                    } else {
                        let start_btn = egui::Button::new(
                            RichText::new(tr("Start Test", "Iniciar Teste"))
                                .color(Color32::WHITE)
                                .strong(),
                        )
                        .fill(ACCENT_ORANGE);
                        if ui.add(start_btn).clicked() {
                            action = LoadTestModalAction::Start;
                        }
                    }
                });
            });

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("Presets:")
                        .size(11.5)
                        .color(palette.text_muted),
                );
                for (label, total, conc) in [
                    (tr("Light (100 / 20)", "Leve (100 / 20)"), 100, 20),
                    (
                        tr("Default (1,000 / 100)", "Padrão (1.000 / 100)"),
                        1_000,
                        100,
                    ),
                    (
                        tr("Heavy (5,000 / 250)", "Pesado (5.000 / 250)"),
                        5_000,
                        250,
                    ),
                    (
                        tr("Extreme (10,000 / 500)", "Extremo (10.000 / 500)"),
                        10_000,
                        500,
                    ),
                ] {
                    if ui
                        .add_enabled(!state.running, egui::Button::new(label).small())
                        .clicked()
                    {
                        state.total_requests = total;
                        state.concurrency = conc;
                    }
                }
            });
        });

        if let Some(err) = &state.error {
            ui.add_space(6.0);
            ui.colored_label(DANGER_RED, err);
        }

        // Live Progress bar
        if state.running {
            ui.add_space(8.0);
            if let Some(p) = &state.progress {
                let frac = (p.completed as f32 / p.total.max(1) as f32).clamp(0.0, 1.0);
                ui.add(
                    egui::ProgressBar::new(frac)
                        .text(format!(
                            "{} / {} ({:.0}%)  ·  {:.0} req/s  ·  {} ok / {} {}",
                            p.completed,
                            p.total,
                            frac * 100.0,
                            p.current_rps,
                            p.succeeded,
                            p.failed,
                            tr("failed", "falhas")
                        ))
                        .animate(true),
                );
            } else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr(
                        "Starting concurrent workers...",
                        "Iniciando workers concorrentes...",
                    ));
                });
            }
        }

        // Results Dashboard
        if let Some(rep) = &state.report {
            ui.add_space(10.0);
            egui::ScrollArea::vertical()
                .id_salt("load_test_report_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    show_load_test_report(ui, rep, palette);
                });
        }
    });

    state.open = is_open;
    action
}

fn show_load_test_report(ui: &mut Ui, rep: &LoadTestReport, palette: Palette) {
    let success_pct = if rep.completed == 0 {
        0.0
    } else {
        (rep.succeeded_2xx_3xx as f64 / rep.completed as f64) * 100.0
    };
    let success_color = if success_pct >= 99.0 {
        SUCCESS_GREEN
    } else if success_pct >= 90.0 {
        WARN_AMBER
    } else {
        DANGER_RED
    };

    // Row 1: Top KPI cards
    ui.columns(4, |cols| {
        kpi_card(
            &mut cols[0],
            "THROUGHPUT",
            &format!("{:.1} req/s", rep.requests_per_sec),
            ACCENT_ORANGE,
            palette,
        );
        kpi_card(
            &mut cols[1],
            tr("SUCCESS (2xx/3xx)", "SUCESSO (2xx/3xx)"),
            &format!(
                "{:.1}% ({}/{})",
                success_pct, rep.succeeded_2xx_3xx, rep.completed
            ),
            success_color,
            palette,
        );
        kpi_card(
            &mut cols[2],
            tr("TOTAL TIME", "TEMPO TOTAL"),
            &format!("{:.2} s", rep.total_duration_ms as f64 / 1000.0),
            palette.text_primary,
            palette,
        );
        kpi_card(
            &mut cols[3],
            tr("DATA RECEIVED", "DADOS RECEBIDOS"),
            &format!(
                "{} ({:.2} MB/s)",
                format_bytes(rep.total_bytes),
                rep.mb_per_sec
            ),
            palette.text_primary,
            palette,
        );
    });

    ui.add_space(10.0);

    // Row 2: Latency Percentiles
    surface_card(palette).show(ui, |ui| {
        ui.label(
            RichText::new(tr("LATENCY (ms)", "LATÊNCIA (ms)"))
                .size(10.5)
                .strong()
                .color(palette.text_muted),
        );
        ui.add_space(6.0);
        ui.columns(7, |cols| {
            for (i, (lbl, val)) in [
                (tr("Min", "Mín"), rep.min_ms),
                (tr("Avg", "Média"), rep.avg_ms),
                ("p50", rep.p50_ms),
                ("p90", rep.p90_ms),
                ("p95", rep.p95_ms),
                ("p99", rep.p99_ms),
                (tr("Max", "Máx"), rep.max_ms),
            ]
            .into_iter()
            .enumerate()
            {
                cols[i].vertical_centered(|ui| {
                    ui.label(RichText::new(lbl).size(11.0).color(palette.text_muted));
                    ui.label(
                        RichText::new(format!("{val:.2}"))
                            .monospace()
                            .strong()
                            .size(13.5)
                            .color(if lbl == "p95" || lbl == "p99" {
                                ACCENT_ORANGE
                            } else {
                                palette.text_primary
                            }),
                    );
                });
            }
        });
    });

    ui.add_space(10.0);

    // Row 3: Status Codes + Latency Histogram
    surface_card(palette).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr("HTTP STATUS:", "STATUS HTTP:"))
                    .size(10.5)
                    .strong()
                    .color(palette.text_muted),
            );
            for (code, count) in &rep.status_counts {
                badge_pill(
                    ui,
                    &format!("{code}: {count}"),
                    status_color(*code),
                    palette.dark,
                    64.0,
                );
            }
            if rep.network_errors > 0 {
                badge_pill(
                    ui,
                    &format!("{}: {}", tr("NET ERROR", "ERRO REDE"), rep.network_errors),
                    DANGER_RED,
                    palette.dark,
                    90.0,
                );
            }
            if rep.cancelled {
                badge_pill(
                    ui,
                    tr("CANCELLED", "CANCELADO"),
                    WARN_AMBER,
                    palette.dark,
                    78.0,
                );
            }
        });

        if !rep.histogram.is_empty() {
            ui.add_space(10.0);
            ui.label(
                RichText::new(tr("LATENCY DISTRIBUTION", "DISTRIBUIÇÃO DE LATÊNCIA"))
                    .size(10.5)
                    .strong()
                    .color(palette.text_muted),
            );
            ui.add_space(4.0);

            let max_bucket = rep
                .histogram
                .iter()
                .map(|(_, c)| *c)
                .max()
                .unwrap_or(1)
                .max(1);
            let bar_max_w = (ui.available_width() - 210.0).max(120.0);

            for (label, count) in &rep.histogram {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [130.0, 18.0],
                        egui::Label::new(
                            RichText::new(label)
                                .monospace()
                                .size(11.0)
                                .color(palette.text_secondary),
                        ),
                    );
                    let ratio = *count as f32 / max_bucket as f32;
                    let (bar_rect, _) =
                        ui.allocate_exact_size(vec2(bar_max_w, 14.0), Sense::hover());
                    ui.painter()
                        .rect_filled(bar_rect, CornerRadius::same(3), palette.code_bg);
                    if *count > 0 {
                        let fill_w = (bar_max_w * ratio).max(3.0);
                        let fill_rect = egui::Rect::from_min_size(bar_rect.min, vec2(fill_w, 14.0));
                        ui.painter()
                            .rect_filled(fill_rect, CornerRadius::same(3), ACCENT_ORANGE);
                    }
                    ui.label(
                        RichText::new(count.to_string())
                            .monospace()
                            .size(11.0)
                            .color(palette.text_primary),
                    );
                });
            }
        }
    });

    if !rep.error_counts.is_empty() {
        ui.add_space(8.0);
        surface_card(palette).show(ui, |ui| {
            ui.label(
                RichText::new(tr("NETWORK / TIMEOUT ERRORS", "ERROS DE REDE / TIMEOUT"))
                    .size(10.5)
                    .strong()
                    .color(DANGER_RED),
            );
            ui.add_space(4.0);
            for (msg, count) in &rep.error_counts {
                ui.label(
                    RichText::new(format!("({count}x) {msg}"))
                        .monospace()
                        .size(11.5)
                        .color(palette.text_secondary),
                );
            }
        });
    }
}

fn kpi_card(ui: &mut Ui, label: &str, value: &str, val_color: Color32, palette: Palette) {
    surface_card(palette)
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(label)
                    .size(10.0)
                    .strong()
                    .color(palette.text_muted),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(value)
                    .size(14.5)
                    .strong()
                    .monospace()
                    .color(val_color),
            );
        });
}
