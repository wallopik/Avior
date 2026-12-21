#![forbid(unsafe_code)]
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod glass;
mod theme;
use avior_protocol::{Invitation, Session, discovery, processes, scan};
use eframe::egui;
use serde_json::Value;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    thread,
};
use theme::*;

enum Event {
    Connected(Invitation, Session),
    Scanned(Value),
    Sent,
    Error(String),
}
struct App {
    glass: glass::Glass,
    key: String,
    instances: std::collections::BTreeMap<PathBuf, (String, bool)>,
    check_processes: bool,
    failed: bool,
    session: Option<(Invitation, Session)>,
    report: Option<Value>,
    preview_open: bool,
    preview: String,
    status: String,
    busy: bool,
    sent: bool,
    tx: Sender<Event>,
    rx: Receiver<Event>,
}
impl Default for App {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            glass: Default::default(),
            key: String::new(),
            instances: Default::default(),
            check_processes: cfg!(windows),
            failed: false,
            session: None,
            report: None,
            preview_open: false,
            preview: String::new(),
            status: String::new(),
            busy: false,
            sent: false,
            tx,
            rx,
        }
    }
}
impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        while let Ok(event) = self.rx.try_recv() {
            self.busy = false;
            self.failed = matches!(event, Event::Error(_));
            match event {
                Event::Connected(invitation, session) => {
                    self.key.clear();
                    self.session = Some((invitation, session));
                    self.status.clear();
                }
                Event::Scanned(report) => {
                    self.preview_open = false;
                    self.preview = serde_json::to_string_pretty(&report).unwrap_or_default();
                    self.report = Some(report);
                    self.status.clear();
                }
                Event::Sent => {
                    self.sent = true;
                    self.status.clear();
                }
                Event::Error(error) => self.status = error,
            }
        }
        let step = usize::from(self.session.is_some()) + usize::from(self.report.is_some());
        let margin = egui::Margin::symmetric(
            (ui.available_width() * 0.10).min(120.) as i8,
            (ui.available_height() * 0.06).min(60.) as i8,
        );
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(margin))
            .show(ui, |ui| {
                let height = ui.available_height();
                self.glass.show(ui);
                let top = height - ui.available_height();
                egui::ScrollArea::vertical()
                    .id_salt(("main", step))
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.set_width(ui.available_width().min(if step == 0 {
                                500.
                            } else {
                                680.
                            }));
                            let id = ui.id().with(("page_height", step, self.busy, self.sent));
                            let measured = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(240.);
                            ui.add_space(((height - measured) * 0.5 - top).max(4.));
                            let start = ui.cursor().top();
                            self.page(ui, step);
                            let actual = ui.min_rect().bottom() - start;
                            if (actual - measured).abs() > 1. {
                                ui.data_mut(|d| d.insert_temp(id, actual));
                                ui.ctx().request_discard("center Avior content");
                            }
                        });
                    });
            });
    }
}
impl App {
    fn page(&mut self, ui: &mut egui::Ui, step: usize) {
        if let Some((_, session)) = &self.session {
            hint(
                ui,
                &format!("{}  ·  {}", session.server_name, session.minecraft_nick),
            );
        }
        title(
            ui,
            match step {
                0 => "Проверка Minecraft",
                1 => "Что проверить?",
                _ if self.sent => "Отчёт отправлен",
                _ => "Отчёт готов",
            },
        );
        if self.busy {
            ui.spinner();
            ui.label(["Подключаемся…", "Собираем отчёт…", "Отправляем отчёт…"][step]);
            return;
        }
        if !self.status.is_empty() {
            ui.colored_label(
                if self.failed {
                    egui::Color32::from_rgb(255, 154, 141)
                } else {
                    ACCENT
                },
                &self.status,
            );
        }
        if let Some((invitation, session)) = self.session.clone() {
            if self.report.is_some() {
                self.review(ui, invitation, session);
            } else {
                self.selection(ui, session);
            }
        } else {
            self.connect(ui);
        }
    }
    fn connect(&mut self, ui: &mut egui::Ui) {
        ui.label("Введите одноразовый ключ от администратора.");
        ui.add_space(10.);
        let input = ui.add(
            egui::TextEdit::singleline(&mut self.key)
                .hint_text("Ключ подключения")
                .horizontal_align(egui::Align::Center)
                .password(true)
                .margin(14)
                .desired_width(330.),
        );
        if input.changed() {
            self.status.clear();
        }
        let ready = !self.key.trim().is_empty();
        if primary(ui, "Подключиться", ready)
            || (ready && input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
        {
            match Invitation::parse(self.key.trim()) {
                Ok(invitation) => {
                    self.busy = true;
                    let tx = self.tx.clone();
                    let ctx = ui.ctx().clone();
                    thread::spawn(move || {
                        let event = match invitation.connect() {
                            Ok(s) => Event::Connected(invitation, s),
                            Err(e) => Event::Error(e),
                        };
                        let _ = tx.send(event);
                        ctx.request_repaint();
                    });
                }
                Err(error) => {
                    self.failed = true;
                    self.status = error.into();
                }
            }
        }
    }
    fn selection(&mut self, ui: &mut egui::Ui, session: Session) {
        hint(
            ui,
            "Перед отправкой вы сможете просмотреть отчёт. Выберите папки Minecraft. В отчёт войдут полные пути, SHA-512 файлов JAR и ZIP ресурспаков, совпадения по именам файлов и папок.",
        );
        let mut changed = false;
        paired_buttons(ui, |ui| {
            if ui
                .add_sized([182., 44.], egui::Button::new("Найти инстансы"))
                .clicked()
            {
                self.failed = false;
                for (path, label) in discovery::installed() {
                    self.instances.entry(path).or_insert((label, false));
                }
                self.status = format!("Найдено инстансов — {}", self.instances.len());
            }
            if ui
                .add_sized([182., 44.], egui::Button::new("Добавить папку"))
                .clicked()
                && let Some(base) = rfd::FileDialog::new().pick_folder()
            {
                self.failed = false;
                let paths = discovery::discover(&base);
                self.status = format!("В папке найдено инстансов — {}", paths.len());
                for path in paths {
                    self.instances
                        .entry(path.clone())
                        .or_insert(("Вручную".into(), path == base));
                }
                changed = true;
            }
        });
        let empty = self.instances.is_empty();
        egui::Frame::new()
            .fill(INK)
            .corner_radius(10)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if empty {
                    hint(
                        ui,
                        "Список пуст. Запустите поиск или укажите папку игры вручную.",
                    );
                }
                egui::ScrollArea::vertical()
                    .id_salt("instances")
                    .max_height(180.)
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            for (path, (label, selected)) in &mut self.instances {
                                changed |= ui
                                    .checkbox(selected, format!("{label} · {}", path.display()))
                                    .changed();
                            }
                        });
                    });
            });
        if cfg!(windows) {
            changed |= ui.checkbox(&mut self.check_processes,"Проверить запущенный Minecraft, пути DLL, Java-агентов и события Sysmon с запуска игры").changed();
        }
        if changed && self.failed {
            self.status.clear();
        }
        let count = self
            .instances
            .values()
            .filter(|(_, selected)| *selected)
            .count();
        hint(ui, &format!("Выбрано папок: {count}"));
        if primary(ui, "Собрать отчёт", count > 0 || self.check_processes) {
            self.busy = true;
            self.report = None;
            self.sent = false;
            let paths: Vec<_> = self
                .instances
                .iter()
                .filter(|(_, (_, selected))| *selected)
                .map(|(path, _)| path.clone())
                .collect();
            let check_processes = self.check_processes;

            let tx = self.tx.clone();
            let ctx = ui.ctx().clone();
            thread::spawn(move || {
                let runtime = check_processes.then(processes::snapshot);
                let result = if paths.is_empty() && check_processes {
                    Ok(
                        serde_json::json!({"schema_version":2,"collectors":[{"id":"minecraft.mods","status":"skipped","files":[]},{"id":"minecraft.resourcepacks","status":"skipped","files":[]}]}),
                    )
                } else {
                    scan::scan_many(&paths)
                };
                let event = match result {
                    Ok(mut report) => {
                        if let Some(snapshot) = runtime {
                            report["minecraft_runtime"] = snapshot;
                        }
                        report["server_name"] = session.server_name.into();
                        report["session_id"] = session.session_id.into();
                        report["minecraft_nick"] = session.minecraft_nick.into();
                        if serde_json::to_vec(&report).unwrap().len() > 4 * 1024 * 1024 {
                            Event::Error("Отчёт больше 4 МиБ. Выберите меньше инстансов".into())
                        } else {
                            Event::Scanned(report)
                        }
                    }
                    Err(error) => Event::Error(error),
                };
                let _ = tx.send(event);
                ctx.request_repaint();
            });
        }
    }
    fn review(&mut self, ui: &mut egui::Ui, invitation: Invitation, session: Session) {
        if let Some(report) = self.report.as_ref() {
            if !self.sent && ui.link("Изменить выбор").clicked() {
                self.report = None;
                self.preview_open = false;
                self.preview.clear();
                self.status.clear();
                return;
            }
            let mut preview = |ui: &mut egui::Ui| {
                preview_button(ui, &mut self.preview_open, report, &self.preview)
            };
            let send = if self.sent {
                preview(ui);
                false
            } else {
                paired_buttons(ui, |ui| {
                    preview(ui);
                    ui.add_sized(
                        [182., 44.],
                        egui::Button::new(egui::RichText::new("Отправить отчёт").color(ACCENT)),
                    )
                    .clicked()
                })
            };
            if send {
                let report = report.clone();
                self.busy = true;
                let tx = self.tx.clone();
                let ctx = ui.ctx().clone();
                thread::spawn(move || {
                    let event = match invitation.upload(&session, &report) {
                        Ok(_) => Event::Sent,
                        Err(error) => Event::Error(error),
                    };
                    let _ = tx.send(event);
                    ctx.request_repaint();
                });
            }
        }
    }
}
fn preview_button(
    ui: &mut egui::Ui,
    open: &mut bool,
    report: &Value,
    preview: &str,
) -> egui::Response {
    let button = ui.add_sized(
        [182., 44.],
        egui::Button::new("Просмотреть отчет").wrap_mode(egui::TextWrapMode::Extend),
    );
    if button.clicked() {
        *open = true;
    }
    if *open {
        report_modal(ui.ctx(), open, report, preview);
    }
    button
}

fn report_modal(ctx: &egui::Context, open: &mut bool, report: &Value, preview: &str) {
    let size = ctx.content_rect().size();
    let saved = egui::Id::new("report_save_result");
    let modal = egui::Modal::new(egui::Id::new("report_preview"))
        .frame(
            egui::Frame::new()
                .fill(BG)
                .corner_radius(16)
                .inner_margin(22),
        )
        .show(ctx, |ui| {
            ui.set_width((size.x - 100.).clamp(280., 740.));
            ui.horizontal(|ui| {
                ui.heading("Просмотр отчёта");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Закрыть").clicked() {
                        ui.close();
                    }
                    if ui.button("Сохранить JSON…").clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .set_file_name("avior-report.json")
                            .save_file()
                    {
                        let success = std::fs::write(path, preview).is_ok();
                        ui.data_mut(|d| d.insert_temp(saved, success));
                    }
                });
            });
            egui::ScrollArea::vertical()
                .max_height(size.y * 0.68)
                .show(ui, |ui| {
                    if let Some(success) = ui.data(|d| d.get_temp::<bool>(saved)) {
                        if success {
                            ui.colored_label(ACCENT, "Отчёт сохранён");
                        } else {
                            ui.colored_label(
                                egui::Color32::from_rgb(255, 154, 141),
                                "Не удалось сохранить отчёт",
                            );
                        }
                    }
                    report_details(ui, report);
                    egui::Frame::new()
                        .fill(INK)
                        .corner_radius(8)
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            egui::ScrollArea::both()
                                .max_height(size.y * 0.44)
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(egui::RichText::new(preview).monospace())
                                            .extend()
                                            .selectable(true),
                                    );
                                });
                        });
                });
        });
    if modal.should_close() {
        ctx.data_mut(|d| d.remove::<bool>(saved));
        *open = false;
    }
}
fn report_details(ui: &mut egui::Ui, report: &Value) {
    if let Some(runtime) = report.get("minecraft_runtime") {
        if runtime["status"] != "ok" {
            ui.label("Проверка процессов недоступна");
        } else {
            ui.label(format!(
                "Процессов Minecraft найдено — {}. Не удалось определить — {}",
                runtime["processes"].as_array().map_or(0, Vec::len),
                runtime["unclassified"]
            ));
            for game in runtime["processes"].as_array().into_iter().flatten() {
                ui.label(format!(
                    "PID {} · модули {} · внешние {} · Sysmon {} · удалённые потоки {}",
                    game["pid"],
                    game["module_status"],
                    game["external_modules"],
                    game["history_status"],
                    game["remote_thread_events"]
                ));
            }
        }
    }
    ui.label(
                        "Внешняя DLL, удалённый поток или совпадение имени сами по себе не доказывают использование чита.",
                    );
}
fn main() -> eframe::Result {
    eframe::run_native(
        "Avior",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([850., 640.])
                .with_min_inner_size([690., 480.]),
            ..Default::default()
        },
        Box::new(|cc| {
            install(&cc.egui_ctx);
            Ok(Box::<App>::default())
        }),
    )
}

#[test]
fn preview_requires_click_and_stays_closed_after_escape() {
    use egui::{Event, Key, PointerButton, RawInput};
    let ctx = egui::Context::default();
    let mut open = App::default().preview_open;
    let mut pos = egui::Pos2::ZERO;
    let mut frame = |events| {
        let mut output = ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                pos = preview_button(ui, &mut open, &Value::Null, "{}")
                    .rect
                    .center();
            },
        );
        output.textures_delta.clear();
        (open, pos)
    };
    let (visible, button) = frame(vec![]);
    assert!(!visible);
    let click = |pressed| Event::PointerButton {
        pos: button,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    frame(vec![Event::PointerMoved(button), click(true)]);
    assert!(frame(vec![click(false)]).0);
    assert!(frame(vec![]).0);
    assert!(
        !frame(vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default()
        }])
        .0
    );
    assert!(!frame(vec![]).0);
}
