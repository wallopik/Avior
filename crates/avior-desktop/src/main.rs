#![forbid(unsafe_code)]
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use avior_protocol::{Invitation, Session, scan};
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
    directory: String,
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
            directory: String::new(),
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
        {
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
                ui.label("Путь к инстансу Minecraft:");
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut self.directory);
                    if ui.button("Выбрать папку").clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .set_title("Инстанс Minecraft")
                            .pick_folder()
                    {
                        self.directory = path.to_string_lossy().into_owned();
                    }
                });
                if ui.button("Собрать отчёт").clicked() {
                    self.busy = true;
                    self.report = None;
                    self.sent = false;
                    let path = PathBuf::from(&self.directory);
                    let session = session.clone();
                    let tx = self.tx.clone();
                    let ctx = ctx.clone();
                    thread::spawn(move || {
                        let event = match scan::scan(&path) {
                            Ok(mut report) => {
                                report["server_name"] = session.server_name.into();
                                report["session_id"] = session.session_id.into();
                                report["minecraft_nick"] = session.minecraft_nick.into();
                                Event::Scanned(report)
                            }
                            Err(error) => Event::Error(error),
                        };
                        let _ = tx.send(event);
                        ctx.request_repaint();
                    });
                }
                if let Some(report) = self.report.clone() {
                    ui.label(
                        "Имена и отпечатки файлов. Отправка выполняется только по вашему нажатию.",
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
        }
    }
}
fn main() -> eframe::Result {
    eframe::run_native(
        "Avior",
        eframe::NativeOptions::default(),
        Box::new(|_| Ok(Box::<App>::default())),
    )
}
