use eframe::egui::{self, Align, Layout, Rect};
pub fn leading() -> Align {
    if crate::i18n::is_rtl() {
        Align::Max
    } else {
        Align::Min
    }
}
pub fn vertical() -> Layout {
    Layout::top_down(leading())
}
pub fn flow() -> Layout {
    if crate::i18n::is_rtl() {
        Layout::right_to_left(Align::Center)
    } else {
        Layout::left_to_right(Align::Center)
    }
}
pub fn trailing() -> Layout {
    if crate::i18n::is_rtl() {
        Layout::left_to_right(Align::Center)
    } else {
        Layout::right_to_left(Align::Center)
    }
}
pub fn mirror(rect: Rect, within: Rect) -> Rect {
    if crate::i18n::is_rtl() {
        Rect::from_min_max(
            egui::pos2(within.left() + within.right() - rect.right(), rect.top()),
            egui::pos2(within.left() + within.right() - rect.left(), rect.bottom()),
        )
    } else {
        rect
    }
}

pub fn horizontal<R>(
    ui: &mut egui::Ui,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let size = egui::vec2(
        ui.available_size_before_wrap().x,
        ui.spacing().interact_size.y,
    );
    ui.allocate_ui_with_layout(size, flow(), content)
}

pub fn window_header(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    #[cfg(target_os = "macos")]
    if !crate::app::is_mobile() && !ui.input(|i| i.viewport().fullscreen == Some(true)) {
        let screen = ui.ctx().viewport_rect();
        let mut rect = ui.available_rect_before_wrap();
        let (inset, height) = crate::platform::mac_open::traffic_light_layout(ui.ctx());
        if rect.top() < screen.top() + height {
            if inset > 0. {
                rect.min.x = rect.left().max(screen.left() + inset + 10.);
            } else if inset < 0. {
                rect.max.x = rect.right().min(screen.right() + inset - 10.);
            }
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), content);
            return;
        }
    }
    content(ui);
}

pub fn window_row(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    window_header(ui, |ui| {
        horizontal(ui, content);
    });
}
