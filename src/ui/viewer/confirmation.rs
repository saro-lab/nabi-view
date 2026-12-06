use super::*;
use crate::ui::direction;

pub(super) fn show(
    ctx: &egui::Context,
    id: &'static str,
    title: &str,
    detail: Option<&str>,
    action: &str,
) -> Option<bool> {
    let screen = ctx.content_rect();
    let padding = if screen.width() < 400. { 18 } else { 24 };
    let inset = 2. * (padding as f32 + 1.);
    let width = (screen.width() - 24. - inset).clamp(1., 400.);
    let id = egui::Id::unique(id);
    let modal = egui::Modal::new(id)
        .area(egui::Modal::default_area(id).default_width(width + inset))
        .frame(
            egui::Frame::NONE
                .fill(SURFACE)
                .inner_margin(padding)
                .corner_radius(12)
                .stroke(egui::Stroke::new(1., HOVER)),
        )
        .backdrop_color(Color32::from_black_alpha(150))
        .show(ctx, |ui| {
            forms::style(ui);
            ui.set_width(width);
            ui.set_max_height((screen.height() - 24. - inset).max(1.));
            egui::ScrollArea::vertical()
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.with_layout(direction::vertical(), |ui| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        ui.add(
                            egui::Label::new(
                                RichText::new(tr(title)).size(19.).strong().color(INK),
                            )
                            .wrap(),
                        );
                        if let Some(detail) = detail {
                            ui.add_space(12.);
                            ui.add(
                                egui::Label::new(RichText::new(tr(detail)).size(14.).color(MUTED))
                                    .wrap(),
                            );
                        }
                        ui.add_space(24.);
                        actions(ui, tr(action))
                    })
                    .inner
                })
                .inner
        });
    ctx.move_to_top(modal.response.layer_id);
    modal
        .inner
        .or_else(|| modal.should_close().then_some(false))
}

fn actions(ui: &mut egui::Ui, action: &str) -> Option<bool> {
    let cancel = tr("cancel");
    let width = ui.available_width();
    let height = forms::height().max(40.);
    let gap = 10.;
    let button_width = |label: &str| {
        let font = egui::TextStyle::Button.resolve(ui.style());
        let text = ui.painter().layout_no_wrap(label.to_owned(), font, INK);
        (text.size().x.ceil() + 32.).max(84.)
    };
    let cancel_width = button_width(cancel);
    let action_width = button_width(action);
    let stacked = cancel_width + gap + action_width > width;
    let layout = if stacked {
        direction::vertical()
    } else {
        direction::trailing()
    };
    ui.allocate_ui_with_layout(egui::vec2(width, height), layout, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        let button = |label, natural| {
            egui::Button::new(label)
                .corner_radius(7)
                .wrap()
                .min_size(egui::vec2(if stacked { width } else { natural }, height))
        };
        let primary = ui
            .scope(|ui| {
                let widgets = &mut ui.visuals_mut().widgets;
                widgets.inactive.weak_bg_fill = ACCENT;
                widgets.hovered.weak_bg_fill = ACCENT.gamma_multiply(1.12);
                widgets.active.weak_bg_fill = ACCENT.gamma_multiply(0.9);
                ui.add(button(RichText::new(action).color(ON_ACCENT), action_width))
            })
            .inner;
        let secondary = ui.add(button(RichText::new(cancel).color(INK), cancel_width));
        for response in [&primary, &secondary] {
            if response.has_focus() {
                focus_ring(ui.painter(), response.rect);
            }
        }
        if primary.clicked() {
            Some(true)
        } else {
            secondary.clicked().then_some(false)
        }
    })
    .inner
}
