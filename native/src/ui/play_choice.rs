//! "Watch Live or Play Recording?" — offered whenever something still
//! being recorded is played, from any screen: the Live guide's currently
//! airing slot, or an in-progress recording picked from Recent / TV Shows.
//! Owned by `App` rather than one screen so every entry point gets the
//! same dialog.

use chrono::{Local, TimeZone};

use crate::api::types::{Channel, Recording};

pub struct PlayChoice {
    pub channel: Channel,
    pub recording: Recording,
}

pub enum PlayChoiceResult {
    None,
    Cancel,
    Live,
    /// Play the in-progress recording; `from_start` ignores any saved
    /// resume position.
    Recording {
        from_start: bool,
    },
}

const WIDTH: f32 = 360.0;

fn fmt_clock(total_secs: f64) -> String {
    let total = total_secs.max(0.0) as u64;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

fn fmt_elapsed(secs: i64) -> String {
    let mins = secs.max(0) / 60;
    if mins >= 60 {
        format!("{}h {}m", mins / 60, mins % 60)
    } else {
        format!("{mins} min")
    }
}

/// A full-width option row: icon, bold label, and a weak one-line
/// description underneath.
fn option_row(ui: &mut egui::Ui, icon: &str, label: &str, detail: &str) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 52.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let visuals = ui.style().interact(&resp);
    let painter = ui.painter();
    painter.rect(rect, 8.0, visuals.weak_bg_fill, visuals.bg_stroke);
    painter.text(
        egui::pos2(rect.left() + 24.0, rect.center().y),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::proportional(18.0),
        visuals.text_color(),
    );
    painter.text(
        egui::pos2(rect.left() + 48.0, rect.top() + 9.0),
        egui::Align2::LEFT_TOP,
        label,
        egui::FontId::proportional(15.0),
        visuals.text_color(),
    );
    painter.text(
        egui::pos2(rect.left() + 48.0, rect.top() + 29.0),
        egui::Align2::LEFT_TOP,
        detail,
        egui::FontId::proportional(12.5),
        ui.visuals().weak_text_color(),
    );
    resp.clicked()
}

pub fn show(ctx: &egui::Context, choice: &PlayChoice, server_url: &str) -> PlayChoiceResult {
    let rec = &choice.recording;
    let chan = &choice.channel;
    let mut result = PlayChoiceResult::None;

    egui::Window::new("play_choice")
        .id(egui::Id::new(("play_choice", &rec.id)))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .frame(egui::Frame::window(&ctx.style()).inner_margin(18.0))
        .show(ctx, |ui| {
            ui.set_width(WIDTH);
            ui.spacing_mut().item_spacing.y = 8.0;

            ui.horizontal(|ui| {
                if let Some(logo) = crate::api::live::channel_logo_url(chan, server_url) {
                    ui.add(
                        egui::Image::new(logo)
                            .max_size(egui::vec2(56.0, 32.0))
                            .show_loading_spinner(false),
                    );
                }
                let channel_label = if chan.name.is_empty() {
                    format!("Channel {}", chan.number)
                } else {
                    format!("{}  ·  {}", chan.name, chan.number)
                };
                ui.label(egui::RichText::new(channel_label).weak());
            });

            ui.add(egui::Label::new(egui::RichText::new(&rec.title).heading()).wrap());
            if let Some(ep) = &rec.episode_title {
                ui.label(egui::RichText::new(ep).italics().weak());
            }

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (dot, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(dot.center(), 4.5, egui::Color32::from_rgb(220, 50, 50));
                let started = Local
                    .timestamp_millis_opt(rec.created_at)
                    .single()
                    .map(|dt| dt.format("%-I:%M %p").to_string())
                    .unwrap_or_default();
                let elapsed = (chrono::Utc::now().timestamp_millis() - rec.created_at) / 1000;
                ui.label(format!(
                    "Recording since {started}  ·  {} so far",
                    fmt_elapsed(elapsed)
                ));
            });

            ui.add_space(6.0);

            if option_row(ui, "📶", "Watch Live", "Join the broadcast as it airs now") {
                result = PlayChoiceResult::Live;
            }
            let resumable = rec.playback_time >= 1.0;
            let recording_detail = if resumable {
                format!("Resume at {}", fmt_clock(rec.playback_time))
            } else {
                "Start from the beginning".to_string()
            };
            if option_row(ui, "⏺", "Play Recording", &recording_detail) {
                result = PlayChoiceResult::Recording { from_start: false };
            }
            if resumable
                && option_row(
                    ui,
                    "⟲",
                    "Start Over",
                    "Play the recording from the beginning",
                )
            {
                result = PlayChoiceResult::Recording { from_start: true };
            }

            ui.add_space(4.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Cancel").clicked() {
                    result = PlayChoiceResult::Cancel;
                }
            });
        });

    if matches!(result, PlayChoiceResult::None) && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        result = PlayChoiceResult::Cancel;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_resume_and_elapsed() {
        assert_eq!(fmt_clock(12.4), "0:12");
        assert_eq!(fmt_clock(3723.0), "1:02:03");
        assert_eq!(fmt_elapsed(59), "0 min");
        assert_eq!(fmt_elapsed(52 * 60), "52 min");
        assert_eq!(fmt_elapsed(65 * 60), "1h 5m");
    }
}
