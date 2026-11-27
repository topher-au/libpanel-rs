//! The geometry of drop zones.
//!
//! A frame is divided into a center rectangle and, for each direction it can be
//! split in, a trapezoid between that edge and the center. The zones are not
//! visible; a preview of the hovered one is drawn instead. See
//! <https://gitlab.gnome.org/GNOME/libpanel/-/issues/3>.
//!
//! [`Area::Start`] is the left edge, also in right-to-left layouts: it inserts
//! before the frame, and [`Paned`](crate::Paned) always lays its children out
//! from the left.

use gtk::{graphene, gsk};

use crate::Area;

/// The depth of a side zone, as a fraction of the frame's size.
const SIDE: f32 = 0.25;
/// The space between a preview and the edge of its zone.
const MARGIN: f32 = 4.0;
const RADIUS: f32 = 10.0;

/// The sides which a frame of `area` can be split towards.
fn sides(area: Area) -> &'static [Area] {
    match area {
        Area::Start | Area::End => &[Area::Top, Area::Bottom],
        Area::Top | Area::Bottom => &[Area::Start, Area::End],
        Area::Center => &[Area::Top, Area::Bottom, Area::Start, Area::End],
    }
}

/// The zone containing the point of a `width` × `height` frame located in
/// `area`. [`Area::Center`] means adding to the frame itself.
///
/// The boundaries between side zones run from the corners of the frame to the
/// corners of the center zone. Points outside the frame count as the nearest
/// side.
pub(crate) fn zone_at(area: Area, width: f32, height: f32, x: f32, y: f32) -> Area {
    if width <= 0.0 || height <= 0.0 {
        return Area::Center;
    }
    let (u, v) = (x / width, y / height);

    // How far the point reaches from the center zone towards each edge, as a
    // fraction of the side zone's depth.
    sides(area)
        .iter()
        .map(|&side| {
            let distance = match side {
                Area::Start => u,
                Area::End => 1.0 - u,
                Area::Top => v,
                _ => 1.0 - v,
            };
            (side, (SIDE - distance) / SIDE)
        })
        .filter(|&(_, depth)| depth > 0.0)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(Area::Center, |(side, _)| side)
}

/// The outline of the preview for `zone` within `bounds`.
///
/// The center is previewed as a rounded rectangle filling the frame, a side as
/// a shape along that edge which bulges towards the middle.
pub(crate) fn preview_path(zone: Area, bounds: &graphene::Rect) -> gsk::Path {
    let margin = MARGIN.min(bounds.width() / 8.0).min(bounds.height() / 8.0);
    let (left, top) = (bounds.x() + margin, bounds.y() + margin);
    let width = (bounds.width() - 2.0 * margin).max(0.0);
    let height = (bounds.height() - 2.0 * margin).max(0.0);
    let (right, bottom) = (left + width, top + height);

    let builder = gsk::PathBuilder::new();

    // The length of the edge the shape sits on, and the size across it.
    let (length, across) = match zone {
        Area::Center => {
            let radius = RADIUS.min(width / 2.0).min(height / 2.0);
            builder.add_rounded_rect(&gsk::RoundedRect::from_rect(
                graphene::Rect::new(left, top, width, height),
                radius,
            ));
            return builder.to_path();
        }
        Area::Top | Area::Bottom => (width, height),
        Area::Start | Area::End => (height, width),
    };

    // Maps a distance along the edge and a depth away from it to the frame.
    let point = |along: f32, depth: f32| match zone {
        Area::Top => (left + along, top + depth),
        Area::Bottom => (left + along, bottom - depth),
        Area::Start => (left + depth, top + along),
        _ => (right - depth, top + along),
    };

    // The shape is half as deep at its ends as in the middle.
    let middle = across * SIDE;
    let end = middle / 2.0;
    let radius = RADIUS.min(end).min(length / 2.0);

    let move_to = |(x, y): (f32, f32)| builder.move_to(x, y);
    let line_to = |(x, y): (f32, f32)| builder.line_to(x, y);
    let curve_to = |(cx, cy): (f32, f32), (x, y): (f32, f32)| builder.quad_to(cx, cy, x, y);

    move_to(point(0.0, end));
    line_to(point(0.0, radius));
    curve_to(point(0.0, 0.0), point(radius, 0.0));
    line_to(point(length - radius, 0.0));
    curve_to(point(length, 0.0), point(length, radius));
    line_to(point(length, end));
    // A quadratic curve reaches half way to its control point.
    curve_to(point(length / 2.0, 2.0 * middle - end), point(0.0, end));
    builder.close();
    builder.to_path()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(area: Area, x: f32, y: f32) -> Area {
        zone_at(area, 400.0, 200.0, x, y)
    }

    #[test]
    fn center_and_sides() {
        assert_eq!(at(Area::Center, 200.0, 100.0), Area::Center);
        assert_eq!(at(Area::Center, 200.0, 10.0), Area::Top);
        assert_eq!(at(Area::Center, 200.0, 190.0), Area::Bottom);
        assert_eq!(at(Area::Center, 10.0, 100.0), Area::Start);
        assert_eq!(at(Area::Center, 390.0, 100.0), Area::End);
        // The center zone spans the middle half in each direction.
        assert_eq!(at(Area::Center, 101.0, 51.0), Area::Center);
        assert_eq!(at(Area::Center, 299.0, 149.0), Area::Center);
        assert_eq!(at(Area::Center, 99.0, 100.0), Area::Start);
        assert_eq!(at(Area::Center, 200.0, 49.0), Area::Top);
    }

    #[test]
    fn corners_are_split_along_the_diagonal() {
        // The diagonal runs from (0, 0) to (100, 50).
        assert_eq!(at(Area::Center, 60.0, 20.0), Area::Top);
        assert_eq!(at(Area::Center, 40.0, 30.0), Area::Start);
        assert_eq!(at(Area::Center, 360.0, 170.0), Area::End);
        assert_eq!(at(Area::Center, 340.0, 180.0), Area::Bottom);
    }

    #[test]
    fn dock_areas_only_split_one_way() {
        for area in [Area::Start, Area::End] {
            assert_eq!(at(area, 1.0, 100.0), Area::Center);
            assert_eq!(at(area, 399.0, 100.0), Area::Center);
            assert_eq!(at(area, 1.0, 10.0), Area::Top);
            assert_eq!(at(area, 399.0, 190.0), Area::Bottom);
        }
        for area in [Area::Top, Area::Bottom] {
            assert_eq!(at(area, 200.0, 1.0), Area::Center);
            assert_eq!(at(area, 200.0, 199.0), Area::Center);
            assert_eq!(at(area, 10.0, 1.0), Area::Start);
            assert_eq!(at(area, 390.0, 199.0), Area::End);
        }
    }

    #[test]
    fn degenerate_and_outside_points() {
        assert_eq!(zone_at(Area::Center, 0.0, 0.0, 0.0, 0.0), Area::Center);
        assert_eq!(at(Area::Center, -5.0, 100.0), Area::Start);
        assert_eq!(at(Area::Center, 200.0, 260.0), Area::Bottom);
    }

    #[test]
    fn previews_stay_within_their_zone() {
        let bounds = graphene::Rect::new(10.0, 20.0, 400.0, 200.0);
        for zone in [
            Area::Center,
            Area::Top,
            Area::Bottom,
            Area::Start,
            Area::End,
        ] {
            let path = preview_path(zone, &bounds);
            let drawn = path.bounds().expect("a preview has an outline");
            assert!(bounds.contains_rect(&drawn), "{zone:?}");
            // The middle of the drawn shape lies in the zone it previews.
            let (x, y) = match zone {
                Area::Center => (200.0, 100.0),
                Area::Top => (200.0, 20.0),
                Area::Bottom => (200.0, 180.0),
                Area::Start => (20.0, 100.0),
                Area::End => (380.0, 100.0),
            };
            let point = graphene::Point::new(x + 10.0, y + 20.0);
            assert!(path.in_fill(&point, gsk::FillRule::Winding), "{zone:?}");
            assert_eq!(zone_at(Area::Center, 400.0, 200.0, x, y), zone);
        }
    }
}
