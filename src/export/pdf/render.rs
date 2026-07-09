use std::collections::HashMap;

use iced::Point;

use super::PdfExportOptions;
use super::content::PdfContent;
use super::layout::{MapBounds, MapTransform, PageLayout, grid_interval};
use super::map_geometry::PdfRectangle;
use crate::label_layout;
use crate::models::map_world::systems::{PersonSystem, RegistrationSystem, StyledObjectSystem};
use crate::models::{EntityId, MapObjectColor, MapObjectRectangle, MapObjectStyle, MapWorld};

pub(super) fn header(content: &mut PdfContent, options: &PdfExportOptions, layout: PageLayout) {
    content.text_centered(
        "/F2",
        layout.title_size,
        layout.width / 2.0,
        layout.height - 120.0,
        &options.title,
    );
    content.text_centered(
        "/F1",
        layout.subtitle_size,
        layout.width / 2.0,
        layout.height - 162.0,
        &options.subtitle,
    );
}

pub(super) fn map(
    cemetery: &MapWorld,
    content: &mut PdfContent,
    options: &PdfExportOptions,
    layout: PageLayout,
) {
    content.stroke_color(0.18, 0.34, 0.36);
    content.line_width(2.0);
    content.rectangle(
        layout.map_left,
        layout.map_bottom,
        layout.map_width(),
        layout.map_height(),
    );
    content.stroke();

    let Some(bounds) = MapBounds::from_map_world(cemetery) else {
        content.text_centered(
            "/F1",
            32.0,
            layout.width / 2.0,
            layout.map_bottom + layout.map_height() / 2.0,
            &options.empty_message,
        );
        return;
    };

    let transform = MapTransform::new(bounds, layout);
    render_grid(content, &bounds, &transform);
    render_styled_objects(content, cemetery, &transform);

    let labels_by_registration_entity = labels_by_registration_entity(cemetery);

    for grave in RegistrationSystem::objects(cemetery) {
        let pdf_rectangle = PdfRectangle::from_map(grave.rectangle, &transform);
        let corners =
            PdfRectangle::corners_from_map(grave.rectangle, grave.rotation_degrees, &transform);
        let (red, green, blue) = rgb(grave.color);

        content.fill_color(red, green, blue);
        content.polygon(&corners);
        content.fill();

        content.stroke_color(0.95, 0.98, 0.98);
        content.line_width(1.25);
        content.polygon(&corners);
        content.stroke();

        render_registration_label(
            content,
            labels_by_registration_entity
                .get(&grave.id)
                .map(Vec::as_slice)
                .unwrap_or_default(),
            &grave.id.to_string(),
            pdf_rectangle.x,
            pdf_rectangle.y,
            pdf_rectangle.width,
            pdf_rectangle.height,
        );
    }
}

pub(super) fn footer(content: &mut PdfContent, options: &PdfExportOptions, layout: PageLayout) {
    content.fill_color(0.22, 0.30, 0.31);
    content.text(
        "/F1",
        layout.footer_size,
        layout.margin,
        72.0,
        &options.footer,
    );
    content.text(
        "/F1",
        layout.footer_size,
        layout.width - layout.margin - 260.0,
        72.0,
        "Requiescat PDF export",
    );
}

fn render_grid(content: &mut PdfContent, bounds: &MapBounds, transform: &MapTransform) {
    let interval = grid_interval(bounds.width().max(bounds.height()));
    let start_x = (bounds.min.x / interval).floor() as i32;
    let end_x = (bounds.max.x / interval).ceil() as i32;
    let start_y = (bounds.min.y / interval).floor() as i32;
    let end_y = (bounds.max.y / interval).ceil() as i32;

    content.stroke_color(0.86, 0.91, 0.91);
    content.line_width(0.35);

    for index in start_x..=end_x {
        let x = index as f32 * interval;
        let a = transform.point(Point::new(x, bounds.min.y));
        let b = transform.point(Point::new(x, bounds.max.y));
        content.line(a.x, a.y, b.x, b.y);
    }

    for index in start_y..=end_y {
        let y = index as f32 * interval;
        let a = transform.point(Point::new(bounds.min.x, y));
        let b = transform.point(Point::new(bounds.max.x, y));
        content.line(a.x, a.y, b.x, b.y);
    }
}

fn render_styled_objects(content: &mut PdfContent, world: &MapWorld, transform: &MapTransform) {
    for object in StyledObjectSystem::objects(world) {
        let (red, green, blue) = rgb(object.color);
        content.stroke_color(red, green, blue);

        match object.style.unwrap_or_default() {
            MapObjectStyle::Wall => render_wall(
                content,
                object.rectangle,
                object.rotation_degrees,
                transform,
            ),
            MapObjectStyle::Road => render_road(
                content,
                object.rectangle,
                object.rotation_degrees,
                transform,
            ),
        }
    }
}

fn render_wall(
    content: &mut PdfContent,
    rectangle: MapObjectRectangle,
    rotation_degrees: f32,
    transform: &MapTransform,
) {
    let pdf_rectangle = PdfRectangle::from_map(rectangle, transform);

    if pdf_rectangle.min_dimension() < 12.0 {
        return;
    }

    content.line_width(2.25);
    for (start, end) in wall_zig_zag_segments(rectangle, rotation_degrees, transform) {
        content.line(start.x, start.y, end.x, end.y);
    }
}

fn render_road(
    content: &mut PdfContent,
    rectangle: MapObjectRectangle,
    rotation_degrees: f32,
    transform: &MapTransform,
) {
    let size = rectangle.size();

    content.line_width(1.75);
    for index in [1.0, 4.0] {
        let x = size.width / 5.0 * index;
        let start = PdfRectangle::point_from_map(rectangle, x, 0.0, rotation_degrees, transform);
        let end =
            PdfRectangle::point_from_map(rectangle, x, size.height, rotation_degrees, transform);

        content.line(start.x, start.y, end.x, end.y);
    }
}

fn wall_zig_zag_segments(
    rectangle: MapObjectRectangle,
    rotation_degrees: f32,
    transform: &MapTransform,
) -> Vec<(Point, Point)> {
    let size = rectangle.size();
    let inset = 5.0_f32.min(size.width.min(size.height) / 4.0);
    let left = inset;
    let right = size.width - inset;
    let center_y = size.height / 2.0;
    let amplitude = (size.height / 5.0).clamp(3.0, 10.0);
    let step = 12.0;
    let mut x = left;
    let mut previous =
        PdfRectangle::point_from_map(rectangle, left, center_y, rotation_degrees, transform);
    let mut high = true;
    let mut segments = Vec::new();

    while x < right {
        x = (x + step).min(right);
        let next_y = if high {
            center_y - amplitude
        } else {
            center_y + amplitude
        };
        let next = PdfRectangle::point_from_map(rectangle, x, next_y, rotation_degrees, transform);
        segments.push((previous, next));
        previous = next;
        high = !high;
    }

    segments
}

fn render_registration_label(
    content: &mut PdfContent,
    rows: &[String],
    fallback: &str,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
) {
    const PADDING: f32 = 2.0;
    const MIN_FONT_SIZE: f32 = 16.0;
    const MAX_FONT_SIZE: f32 = 28.0;

    let font_size = (width / 8.5).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
    let row_height = font_size * 1.2;
    let max_rows = ((height - PADDING * 2.0) / row_height).floor().max(0.0) as usize;
    if max_rows == 0 {
        return;
    }

    let rows = label_layout::visible_rows(rows, fallback, max_rows);
    let max_characters = label_layout::character_capacity(width - PADDING * 2.0, font_size);
    let total_height = rows.len() as f32 * row_height;
    let first_baseline = y + height / 2.0 + total_height / 2.0 - font_size;

    content.fill_color(1.0, 1.0, 1.0);
    for (index, row) in rows.into_iter().enumerate() {
        let row = label_layout::truncate(&row, max_characters);
        if row.is_empty() {
            continue;
        }
        content.text_centered(
            "/F2",
            font_size,
            x + width / 2.0,
            first_baseline - index as f32 * row_height,
            &row,
        );
    }
}

fn labels_by_registration_entity(cemetery: &MapWorld) -> HashMap<EntityId, Vec<String>> {
    let mut labels = HashMap::new();

    for person in PersonSystem::all(cemetery) {
        if let Some(registration_entity) = person.registered_entity() {
            labels
                .entry(registration_entity)
                .or_insert_with(Vec::new)
                .push(person.display_name());
        }
    }

    labels
}

fn rgb(color: MapObjectColor) -> (f32, f32, f32) {
    let (red, green, blue) = color.to_rgb8();
    let red = red as f32 / 255.0;
    let green = green as f32 / 255.0;
    let blue = blue as f32 / 255.0;
    (red, green, blue)
}
