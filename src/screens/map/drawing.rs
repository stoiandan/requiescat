use std::collections::{HashMap, HashSet};

use iced::widget::canvas;
use iced::{Point, Rectangle, Vector};

use super::Camera;
use super::map_canvas::CanvasState;
use super::map_editor::MapEditor;
use crate::label_layout;
use crate::models::map_world::systems::{PersonSystem, RegistrationSystem, StyledObjectSystem};
use crate::models::{EntityId, EntitySnapshot, MapObjectRectangle, MapObjectStyle, MapWorld};
use crate::theme;

const MIN_SCREEN_LENGTH: f32 = 10.0;
const WALL_AMPLITUDE: f32 = 10.0;
const WALL_STEP: f32 = 20.0;
const ROAD_HALF_WIDTH: f32 = 8.0;
const VISIBILITY_PADDING: f32 = WALL_AMPLITUDE.max(ROAD_HALF_WIDTH);

pub fn grid(frame: &mut canvas::Frame, camera: &Camera, bounds: Rectangle) {
    const SQUARE_SIZE: f32 = 50.0;
    const LABEL_INTERVAL: i32 = 2;

    let top_left = camera.screen_to_world(Point::ORIGIN);
    let bottom_right = camera.screen_to_world(Point::new(bounds.width, bounds.height));
    let line_color = iced::Color::from_rgba(0.55, 0.72, 0.72, 0.25);
    let axis_color = iced::Color::from_rgba(0.65, 0.90, 0.88, 0.55);
    let label_color = iced::Color::from_rgba(0.75, 0.90, 0.88, 0.75);

    let start_x = (top_left.x / SQUARE_SIZE).floor() as i32;
    let end_x = (bottom_right.x / SQUARE_SIZE).ceil() as i32;
    let start_y = (top_left.y / SQUARE_SIZE).floor() as i32;
    let end_y = (bottom_right.y / SQUARE_SIZE).ceil() as i32;

    for index in start_x..=end_x {
        let world_x = index as f32 * SQUARE_SIZE;
        let screen_x = camera.world_to_screen(Point::new(world_x, 0.0)).x;
        let path = canvas::Path::line(
            Point::new(screen_x, 0.0),
            Point::new(screen_x, bounds.height),
        );

        frame.stroke(
            &path,
            canvas::Stroke::default()
                .with_color(if index == 0 { axis_color } else { line_color })
                .with_width(if index == 0 { 2.0 } else { 1.0 }),
        );

        if index % LABEL_INTERVAL == 0 {
            frame.fill_text(canvas::Text {
                content: format!("{world_x:.0}"),
                position: Point::new(screen_x + 4.0, 4.0),
                color: label_color,
                size: iced::Pixels(11.0),
                ..Default::default()
            });
        }
    }

    for index in start_y..=end_y {
        let world_y = index as f32 * SQUARE_SIZE;
        let screen_y = camera.world_to_screen(Point::new(0.0, world_y)).y;
        let path = canvas::Path::line(
            Point::new(0.0, screen_y),
            Point::new(bounds.width, screen_y),
        );

        frame.stroke(
            &path,
            canvas::Stroke::default()
                .with_color(if index == 0 { axis_color } else { line_color })
                .with_width(if index == 0 { 2.0 } else { 1.0 }),
        );

        if index % LABEL_INTERVAL == 0 {
            frame.fill_text(canvas::Text {
                content: format!("{world_y:.0}"),
                position: Point::new(4.0, screen_y + 4.0),
                color: label_color,
                size: iced::Pixels(11.0),
                ..Default::default()
            });
        }
    }
}

pub fn registration_object_preview(
    frame: &mut canvas::Frame,
    state: &CanvasState,
    camera: &Camera,
) {
    if let Some(current_drag) = state.current_drag_position() {
        let start = state.left_pressed_at().unwrap_or(current_drag);
        let preview = MapObjectRectangle::from_corners(start, current_drag);
        let path = rotated_rectangle_path(preview, 0.0, camera);

        frame.stroke(
            &path,
            canvas::Stroke {
                width: 2.0,
                style: canvas::Style::Solid(iced::Color::WHITE),
                line_dash: canvas::LineDash {
                    segments: &[6.0, 4.0],
                    offset: 0,
                },
                ..Default::default()
            },
        );
    }
}

pub fn styled_object_preview(
    frame: &mut canvas::Frame,
    state: &CanvasState,
    camera: &Camera,
    style: MapObjectStyle,
    color: iced::Color,
) {
    let Some(current_drag) = state.current_drag_position() else {
        return;
    };

    let start = state.left_pressed_at().unwrap_or(current_drag);
    draw_world_styled_object(frame, start, current_drag, camera, color, style, true);
}

pub fn styled_objects(
    frame: &mut canvas::Frame,
    world: &MapWorld,
    camera: &Camera,
    bounds: Rectangle,
) {
    for object in StyledObjectSystem::objects(world) {
        let (start, end) = styled_object_line_points(&object);
        let Some(line) = ScreenLine::from_world(start, end, camera) else {
            continue;
        };

        if !line.is_visible(bounds) {
            continue;
        }

        draw_styled_object(
            frame,
            line,
            object.color.to_iced(),
            object.style.unwrap_or_default(),
            false,
        );
    }
}

fn draw_world_styled_object(
    frame: &mut canvas::Frame,
    start: Point,
    current_drag: Point,
    camera: &Camera,
    color: iced::Color,
    style: MapObjectStyle,
    preview: bool,
) {
    let Some(line) = ScreenLine::from_world(start, current_drag, camera) else {
        return;
    };

    draw_styled_object(frame, line, color, style, preview)
}

fn draw_styled_object(
    frame: &mut canvas::Frame,
    line: ScreenLine,
    color: iced::Color,
    style: MapObjectStyle,
    preview: bool,
) {
    match style {
        MapObjectStyle::Wall => draw_wall(frame, line, color, preview),
        MapObjectStyle::Road => draw_road(frame, line, color, preview),
    }
}

fn draw_wall(frame: &mut canvas::Frame, line: ScreenLine, color: iced::Color, preview: bool) {
    frame.stroke(
        &wall_zig_zag(line),
        canvas::Stroke::default()
            .with_color(color)
            .with_width(if preview { 1.5 } else { 2.0 }),
    );
}

fn draw_road(frame: &mut canvas::Frame, line: ScreenLine, color: iced::Color, preview: bool) {
    let dash = canvas::LineDash {
        segments: &[10.0, 6.0],
        offset: 0,
    };

    for offset in [
        -line.normal * ROAD_HALF_WIDTH,
        line.normal * ROAD_HALF_WIDTH,
    ] {
        frame.stroke(
            &canvas::Path::line(line.start + offset, line.end + offset),
            canvas::Stroke {
                width: if preview { 1.5 } else { 2.0 },
                style: canvas::Style::Solid(color),
                line_dash: dash,
                ..Default::default()
            },
        );
    }
}

fn wall_zig_zag(line: ScreenLine) -> canvas::Path {
    let amplitude = WALL_AMPLITUDE.min(line.length / 3.0);

    canvas::Path::new(|builder| {
        builder.move_to(line.start);

        let mut distance = 0.0;
        let mut zig = true;
        while distance < line.length {
            distance = (distance + WALL_STEP).min(line.length);
            let center = line.point_at(distance);
            let offset = line.normal * if zig { -amplitude } else { amplitude };
            builder.line_to(center + offset);
            zig = !zig;
        }
    })
}

fn styled_object_line_points(object: &EntitySnapshot) -> (Point, Point) {
    let rectangle = object.rectangle;
    let rotation_degrees = object.rotation_degrees;
    let width = rectangle.size().width;

    (
        rectangle.point_at_rotated(width / 2.0, 0.0, rotation_degrees),
        rectangle.point_at_rotated(width / 2.0, rectangle.size().height, rotation_degrees),
    )
}

pub fn rotation_handles(frame: &mut canvas::Frame, editor: &MapEditor) {
    for id in editor.rotation_targets() {
        let Some(position) = editor.rotation_handle_position(id) else {
            continue;
        };

        let screen_position = editor.camera().world_to_screen(position);
        let dot = canvas::Path::circle(screen_position, 6.0);

        frame.fill(&dot, iced::Color::WHITE);
        frame.stroke(
            &dot,
            canvas::Stroke::default()
                .with_color(theme::ACCENT_ACTIVE)
                .with_width(2.0),
        );
    }
}

pub fn registration_objects(
    frame: &mut canvas::Frame,
    cemetery: &MapWorld,
    camera: &Camera,
    bounds: Rectangle,
    selected_registration_entity: Option<EntityId>,
    highlighted_registration_entities: &[EntityId],
    registration_label: impl Fn(EntityId) -> String,
) {
    let visible_registration_objects = RegistrationSystem::objects(cemetery)
        .into_iter()
        .filter(|grave| {
            registration_object_is_visible(grave.rectangle, grave.rotation_degrees, camera, bounds)
        })
        .collect::<Vec<_>>();
    let visible_registration_entities = visible_registration_objects
        .iter()
        .map(|grave| grave.id)
        .collect::<HashSet<_>>();
    let labels_by_entity = registration_labels_by_entity(cemetery, &visible_registration_entities);

    for grave in visible_registration_objects {
        let rectangle = grave.rectangle;
        let path = rotated_rectangle_path(rectangle, grave.rotation_degrees, camera);
        let registration_entity = grave.id;

        frame.fill(&path, grave.color.to_iced());
        registration_labels(
            frame,
            labels_by_entity
                .get(&registration_entity)
                .map(Vec::as_slice)
                .unwrap_or_default(),
            &registration_label(registration_entity),
            rectangle,
            grave.rotation_degrees,
            camera,
        );

        if Some(registration_entity) == selected_registration_entity
            || highlighted_registration_entities.contains(&registration_entity)
        {
            frame.stroke(
                &path,
                canvas::Stroke::default()
                    .with_color(iced::Color::from_rgba8(2, 14, 16, 0.85))
                    .with_width(6.0),
            );
            frame.stroke(
                &path,
                canvas::Stroke::default()
                    .with_color(theme::BORDER_BRIGHT)
                    .with_width(3.0),
            );
        }
    }
}

fn registration_object_is_visible(
    rectangle: MapObjectRectangle,
    rotation_degrees: f32,
    camera: &Camera,
    bounds: Rectangle,
) -> bool {
    let corners = rectangle
        .corners_rotated(rotation_degrees)
        .map(|corner| camera.world_to_screen(corner));
    let min_x = corners
        .iter()
        .map(|corner| corner.x)
        .fold(f32::INFINITY, f32::min);
    let max_x = corners
        .iter()
        .map(|corner| corner.x)
        .fold(f32::NEG_INFINITY, f32::max);
    let min_y = corners
        .iter()
        .map(|corner| corner.y)
        .fold(f32::INFINITY, f32::min);
    let max_y = corners
        .iter()
        .map(|corner| corner.y)
        .fold(f32::NEG_INFINITY, f32::max);

    max_x >= 0.0 && max_y >= 0.0 && min_x <= bounds.width && min_y <= bounds.height
}

fn rotated_rectangle_path(
    rectangle: MapObjectRectangle,
    rotation_degrees: f32,
    camera: &Camera,
) -> canvas::Path {
    let corners = rectangle
        .corners_rotated(rotation_degrees)
        .map(|corner| camera.world_to_screen(corner));

    canvas::Path::new(|builder| {
        builder.move_to(corners[0]);
        builder.line_to(corners[1]);
        builder.line_to(corners[2]);
        builder.line_to(corners[3]);
        builder.close();
    })
}

fn registration_labels(
    frame: &mut canvas::Frame,
    rows: &[String],
    fallback: &str,
    rectangle: MapObjectRectangle,
    rotation_degrees: f32,
    camera: &Camera,
) {
    const PADDING: f32 = 1.0;
    const MIN_FONT_SIZE: f32 = 9.0;
    const MAX_FONT_SIZE: f32 = 13.0;

    let top_left = camera.world_to_screen(rectangle.top_left());
    let center = camera.world_to_screen(rectangle.center());
    let size = rectangle.size() * camera.zoom;
    let font_size = label_font_size(size.width);
    let row_height = font_size * 1.25;
    let max_rows = ((size.height - PADDING * 2.0) / row_height).floor() as usize;
    if max_rows == 0 {
        return;
    }

    let rows = label_layout::visible_rows(rows, fallback, max_rows);
    let max_width = (size.width - PADDING * 2.0).max(0.0);
    let max_characters = label_layout::character_capacity(max_width, font_size);

    frame.with_save(|frame| {
        frame.translate(Vector::new(center.x, center.y));
        frame.rotate(rotation_degrees.to_radians());
        frame.translate(Vector::new(-center.x, -center.y));

        for (index, row) in rows.into_iter().enumerate() {
            let row = label_layout::truncate(&row, max_characters);
            if row.is_empty() {
                continue;
            }

            frame.fill_text(canvas::Text {
                content: row,
                position: Point::new(
                    top_left.x + size.width / 2.0,
                    top_left.y + PADDING + index as f32 * row_height + row_height / 2.0,
                ),
                max_width,
                color: iced::Color::WHITE,
                size: iced::Pixels(font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE)),
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });
        }
    });
}

fn label_font_size(screen_width: f32) -> f32 {
    (screen_width / 8.5).clamp(9.0, 13.0)
}

fn registration_labels_by_entity(
    cemetery: &MapWorld,
    visible_registration_entities: &HashSet<EntityId>,
) -> HashMap<EntityId, Vec<String>> {
    let mut labels = HashMap::new();

    for person in PersonSystem::all(cemetery) {
        if let Some(registration_entity) =
            person.registered_entity().filter(|registration_entity| {
                visible_registration_entities.contains(registration_entity)
            })
        {
            labels
                .entry(registration_entity)
                .or_insert_with(Vec::new)
                .push(person.display_name());
        }
    }

    labels
}

#[derive(Debug, Clone, Copy)]
struct ScreenLine {
    start: Point,
    end: Point,
    length: f32,
    normal: Vector,
}

impl ScreenLine {
    fn from_world(start: Point, end: Point, camera: &Camera) -> Option<Self> {
        Self::new(camera.world_to_screen(start), camera.world_to_screen(end))
    }

    fn new(start: Point, end: Point) -> Option<Self> {
        let delta = end - start;
        let length = (delta.x.powi(2) + delta.y.powi(2)).sqrt();
        if length < MIN_SCREEN_LENGTH {
            return None;
        }

        Some(Self {
            start,
            end,
            length,
            normal: Vector::new(-delta.y / length, delta.x / length),
        })
    }

    fn point_at(self, distance: f32) -> Point {
        let progress = distance / self.length;
        Point::new(
            self.start.x + (self.end.x - self.start.x) * progress,
            self.start.y + (self.end.y - self.start.y) * progress,
        )
    }

    fn is_visible(self, bounds: Rectangle) -> bool {
        let min_x = self.start.x.min(self.end.x) - VISIBILITY_PADDING;
        let max_x = self.start.x.max(self.end.x) + VISIBILITY_PADDING;
        let min_y = self.start.y.min(self.end.y) - VISIBILITY_PADDING;
        let max_y = self.start.y.max(self.end.y) + VISIBILITY_PADDING;

        max_x >= 0.0 && max_y >= 0.0 && min_x <= bounds.width && min_y <= bounds.height
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_font_size_is_clamped_to_avoid_zoom_jumps() {
        assert_eq!(label_font_size(20.0), 9.0);
        assert_eq!(label_font_size(500.0), 13.0);
    }
}
