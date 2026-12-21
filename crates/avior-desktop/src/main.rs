#![forbid(unsafe_code)]
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use avior_protocol::{Invitation, Session, discovery, processes, scan};
use eframe::egui;
use serde_json::Value;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    thread,
};

enum Event {
    Connected(Invitation, Session),
    Scanned(Value),
    Sent,
    Error(String),
}
struct App {
    key: String,
    instances: std::collections::BTreeMap<PathBuf, (String, bool)>,
    check_processes: bool,
    save_path: String,
    session: Option<(Invitation, Session)>,
    report: Option<Value>,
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
            key: String::new(),
            instances: Default::default(),
            check_processes: cfg!(windows),
            save_path: "avior-report.json".into(),
            session: None,
            report: None,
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
        let ctx = ui.ctx().clone();
        while let Ok(event) = self.rx.try_recv() {
            self.busy = false;
            match event {
                Event::Connected(invitation, session) => {
                    self.key.clear();
                    self.session = Some((invitation, session));
                    self.status = "Подключено".into();
                }
                Event::Scanned(report) => {
                    self.preview = serde_json::to_string_pretty(&report).unwrap_or_default();
                    self.report = Some(report);
                    self.status = "Проверьте отчёт перед отправкой".into();
                }
                Event::Sent => {
                    self.sent = true;
                    self.status = "Отчёт отправлен".into();
                }
                Event::Error(error) => self.status = error,
            }
        }
        egui::ScrollArea::vertical().id_salt("main").show(ui,|ui|{
            ui.heading("Avior");
            ui.label(&self.status);
            if self.busy {
                ui.spinner();
                return;
            }
            if self.session.is_none() {
                ui.label("Введите одноразовый ключ администратора");
                ui.add(
                    egui::TextEdit::singleline(&mut self.key)
                        .password(true)
                        .desired_width(500.0),
                );
                if ui.button("Подключиться").clicked() {
                    match Invitation::parse(self.key.trim()) {
                        Ok(invitation) => {
                            self.busy = true;
                            let tx = self.tx.clone();
                            let ctx = ctx.clone();
                            thread::spawn(move || {
                                let event = match invitation.connect() {
                                    Ok(s) => Event::Connected(invitation, s),
                                    Err(e) => Event::Error(e),
                                };
                                let _ = tx.send(event);
                                ctx.request_repaint();
                            });
                        }
                        Err(error) => self.status = error.into(),
                    }
                }
            } else if let Some((invitation, session)) = self.session.clone() {
                ui.label(format!(
                    "{} · {}",
                    session.server_name, session.minecraft_nick
                ));
                ui.label("Выберите инстансы. В отчёт попадут полные пути, SHA-512 всех JAR и ZIP ресурспаков, совпадения по именам файлов и папок.");
                let mut changed = false;
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Найти инстансы").clicked() {
                        for (path, label) in discovery::installed() {
                            self.instances.entry(path).or_insert((label, false));
                        }
                        self.status = format!("Найдено инстансов — {}", self.instances.len());
                    }
                    if ui.button("Добавить папку").clicked()
                        && let Some(base) = rfd::FileDialog::new().pick_folder()
                    {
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
                egui::ScrollArea::vertical()
                    .id_salt("instances")
                    .max_height(130.)
                    .show(ui, |ui| {
                        for (path, (label, selected)) in &mut self.instances {
                            changed |= ui
                                .checkbox(selected, format!("{label} · {}", path.display()))
                                .changed();
                        }
                    });
                if cfg!(windows) {
                    changed |= ui.checkbox(&mut self.check_processes,"Проверить запущенный Minecraft, пути DLL, Java-агентов и события Sysmon с запуска игры").changed();
                }
                if changed {
                    self.report = None;
                    self.preview.clear();
                }
                if ui.button("Собрать отчёт").clicked() {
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
                    let session = session.clone();
                    let tx = self.tx.clone();
                    let ctx = ctx.clone();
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
                                    Event::Error(
                                        "Отчёт больше 4 МиБ. Выберите меньше инстансов".into(),
                                    )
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
                if let Some(report) = self.report.as_ref() {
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
                                    game["pid"], game["module_status"], game["external_modules"], game["history_status"],game["remote_thread_events"]
                                ));
                            }
                        }
                    }
                    ui.label(
                        "Внешняя DLL, удалённый поток или совпадение имени сами по себе не доказывают использование чита. Отправка выполняется только по вашему нажатию.",
                    );
                    egui::ScrollArea::vertical()
                        .max_height(280.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut self.preview)
                                    .interactive(false)
                                    .desired_width(f32::INFINITY),
                            );
                        });
                    ui.horizontal(|ui| {
                        ui.label("Файл отчёта:");
                        ui.text_edit_singleline(&mut self.save_path);
                        if ui.button("Сохранить").clicked() {
                            self.status = match std::fs::write(&self.save_path, &self.preview) {
                                Ok(()) => "Отчёт сохранён".into(),
                                Err(_) => "Не удалось сохранить отчёт".into(),
                            };
                        }
                    });
                    if !self.sent && ui.button("Отправить отчёт").clicked() {
                        let report = report.clone();
                        self.busy = true;
                        let tx = self.tx.clone();
                        let ctx = ctx.clone();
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
        });
    }
}
fn main() -> eframe::Result {
    eframe::run_native(
        "Avior",
        eframe::NativeOptions::default(),
        Box::new(|_| Ok(Box::<App>::default())),
    )
}
