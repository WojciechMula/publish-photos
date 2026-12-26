use crate::icons::ICON_CHECK;
use crate::icons::ICON_CLOSE;
use egui::pos2;
use egui::vec2;
use egui::Align2;
use egui::Color32;
use egui::CornerRadius;
use egui::Rect;
use egui::Role;
use egui::Sense;
use egui::StrokeKind;
use egui::TextStyle;
use egui::Ui;
use egui::WidgetInfo;

/// Colors of the answers to a tag suggestion.
pub const WRONG_COLOR: Color32 = Color32::from_rgb(0xb2, 0x22, 0x22);
pub const FINE_COLOR: Color32 = Color32::from_rgb(0x36, 0x64, 0x8b);
pub const CORRECT_COLOR: Color32 = Color32::DARK_GREEN;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuggestionAction {
    Add,
    Fine,
    Wrong,
}

/// A suggested tag with its answers, drawn as a single rectangle divided into
/// parts:
///
/// ```text
/// +-------+---+---+
/// | + tag | ✓ | x |
/// +-------+---+---+
/// ```
///
/// A part gets the color of its answer when hovered. The answers which cannot
/// be given are left out.
pub fn suggestion_button(
    ui: &mut Ui,
    tag: &str,
    can_fine: bool,
    can_wrong: bool,
) -> Option<SuggestionAction> {
    let parts = [
        (
            true,
            SuggestionAction::Add,
            format!("+ {tag}"),
            CORRECT_COLOR,
            "add this tag".to_owned(),
        ),
        (
            can_fine,
            SuggestionAction::Fine,
            ICON_CHECK.to_owned(),
            FINE_COLOR,
            format!("{tag} fits, but don't add it"),
        ),
        (
            can_wrong,
            SuggestionAction::Wrong,
            ICON_CLOSE.to_owned(),
            WRONG_COLOR,
            format!("{tag} is wrong"),
        ),
    ];

    let font = TextStyle::Button.resolve(ui.style());
    let padding = ui.spacing().button_padding.x;
    let height = ui.spacing().interact_size.y;
    let parts: Vec<_> = parts
        .into_iter()
        .filter(|part| part.0)
        .map(|(_, action, label, color, hover)| {
            let text =
                ui.painter()
                    .layout_no_wrap(label.clone(), font.clone(), Color32::PLACEHOLDER);
            // the icons get square parts at least
            let width = (text.size().x + 2.0 * padding).max(height);
            (action, label, text, width, color, hover)
        })
        .collect();

    // one allocation, so the parts are never split between lines
    let total: f32 = parts.iter().map(|part| part.3).sum();
    let (rect, response) = ui.allocate_exact_size(vec2(total, height), Sense::hover());

    let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
    let radius = ui.visuals().widgets.inactive.corner_radius;
    let count = parts.len();
    let mut left = rect.left();
    let mut result = None;
    for (index, (action, label, text, width, color, hover)) in parts.into_iter().enumerate() {
        let part = Rect::from_min_size(pos2(left, rect.top()), vec2(width, height));
        left += width;

        let part_response = ui
            .interact(part, response.id.with(index), Sense::click())
            .on_hover_text(hover);
        part_response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &label));
        if part_response.clicked() {
            result = Some(action);
        }

        if !ui.is_rect_visible(part) {
            continue;
        }

        let (fill, text_color) = if part_response.hovered() || part_response.has_focus() {
            (color, Color32::WHITE)
        } else {
            let visuals = ui.visuals().widgets.inactive;
            (visuals.weak_bg_fill, visuals.text_color())
        };
        // only the outer corners are rounded
        let mut corners = CornerRadius::ZERO;
        if index == 0 {
            corners.nw = radius.nw;
            corners.sw = radius.sw;
        }
        if index + 1 == count {
            corners.ne = radius.ne;
            corners.se = radius.se;
        }

        ui.painter().rect_filled(part, corners, fill);
        if index > 0 {
            ui.painter().vline(part.left(), part.y_range(), stroke);
        }
        let text_rect = Align2::CENTER_CENTER.align_size_within_rect(text.size(), part);
        ui.painter().galley(text_rect.min, text, text_color);
    }

    ui.painter()
        .rect_stroke(rect, radius, stroke, StrokeKind::Inside);

    result
}
