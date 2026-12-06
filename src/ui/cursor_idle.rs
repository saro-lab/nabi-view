use eframe::egui::{self, CursorIcon, Event};
use std::time::Duration;

#[derive(Default)]
pub struct CursorIdle {
    last_activity: Option<f64>,
    last_position: Option<egui::Pos2>,
    inside: bool,
    fullscreen_visibility: Option<bool>,
}

impl CursorIdle {
    pub fn observe(&mut self, ctx: &egui::Context, fullscreen: bool) {
        ctx.input(|input| {
            let inside = input.focused && input.pointer.hover_pos().is_some();
            let mut moved = false;
            for event in &input.events {
                match event {
                    Event::PointerMoved(position) => {
                        moved |= self.last_position != Some(*position);
                        self.last_position = Some(*position);
                    }
                    Event::MouseMoved(delta) => moved |= *delta != egui::Vec2::ZERO,
                    Event::WindowFocused(true) if fullscreen => self.fullscreen_visibility = None,
                    _ => {}
                }
            }
            let activity = input.events.iter().any(|event| {
                matches!(
                    event,
                    Event::PointerMoved(_) | Event::PointerButton { .. } | Event::MouseWheel { .. }
                )
            });
            let reset = if fullscreen {
                input.focused && moved
            } else {
                !inside || !self.inside || activity || input.pointer.any_down()
            };
            if reset || self.last_activity.is_none() {
                self.last_activity = Some(input.time);
            }
            self.inside = inside;
        });
    }

    pub fn apply(&mut self, ctx: &egui::Context, delay_ms: u32, fullscreen: bool) {
        let (now, focused) = ctx.input(|input| (input.time, input.focused));
        let mut hidden = false;
        if focused && (fullscreen || self.inside) {
            let remaining = self.last_activity.unwrap_or(now) + delay_ms as f64 / 1000. - now;
            hidden = remaining <= 0.;
            if hidden {
                ctx.set_cursor_icon(CursorIcon::None);
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64(remaining));
            }
        }
        let visibility = fullscreen.then_some(!hidden);
        if visibility != self.fullscreen_visibility {
            ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(!hidden));
            self.fullscreen_visibility = visibility;
        }
    }
}
