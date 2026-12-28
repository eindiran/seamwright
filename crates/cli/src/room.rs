//! Free space inside a pattern, for its title and its grain line.

use kurbo::{Point, Rect, Vec2};

pub(crate) struct Room {
    outline: Vec<Point>,
    /// Lines that nothing may cover. The outline is among them.
    lines: Vec<(Point, Point)>,
    boxes: Vec<Rect>,
}

/// True when a line passes through a box.
pub(crate) fn crosses((a, b): (Point, Point), area: Rect) -> bool {
    let (mut enters, mut leaves) = (0.0_f64, 1.0_f64);
    let along = b - a;
    for (start, step, low, high) in [
        (a.x, along.x, area.x0, area.x1),
        (a.y, along.y, area.y0, area.y1),
    ] {
        if step.abs() < 1e-12 {
            if start < low || start > high {
                return false;
            }
            continue;
        }
        let (first, second) = ((low - start) / step, (high - start) / step);
        enters = enters.max(first.min(second));
        leaves = leaves.min(first.max(second));
    }
    enters <= leaves
}

/// True when a point is inside a closed line.
pub(crate) fn is_inside(outline: &[Point], p: Point) -> bool {
    let next = outline.iter().cycle().skip(1);
    let crossed = outline.iter().zip(next).filter(|(a, b)| {
        (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
    });
    crossed.count() % 2 == 1
}

/// The upright box around a turned one.
fn around(center: Point, size: Vec2, angle: f64) -> Rect {
    let (sin, cos) = (angle.sin().abs(), angle.cos().abs());
    let size = Vec2::new(size.x * cos + size.y * sin, size.x * sin + size.y * cos);
    Rect::from_center_size(center, size.to_size())
}

impl Room {
    /// The inside of a closed line.
    pub fn new(outline: Vec<Point>) -> Self {
        let next = outline.iter().cycle().skip(1);
        let lines = outline.iter().copied().zip(next.copied()).collect();
        Self {
            outline,
            lines,
            boxes: Vec::new(),
        }
    }

    /// Takes the space of a turned box.
    pub fn fill(&mut self, center: Point, size: Vec2, angle: f64) {
        self.boxes.push(around(center, size, angle));
    }

    /// True when a turned box covers nothing that is there. For a box that is neither upright nor
    /// level, lines are not looked at: the space around it is much larger than itself.
    pub fn has_room(&self, center: Point, size: Vec2, angle: f64) -> bool {
        let area = around(center, size, angle);
        let is_square = angle.sin().abs().min(angle.cos().abs()) < 0.02;
        if is_square {
            self.is_free(area)
        } else {
            !self.boxes.iter().any(|b| b.overlaps(area))
        }
    }

    /// True when a turned box is on the piece, and no line crosses its middle from end to end.
    pub fn is_uncrossed(&self, center: Point, size: Vec2, angle: f64) -> bool {
        let half = Vec2::from_angle(angle) * (size.x / 2.0);
        let (from, to) = (center - half, center + half);
        let turn = |a: Point, b: Point, p: Point| (b - a).cross(p - a);
        let is_on = [from, center, to]
            .iter()
            .all(|p| is_inside(&self.outline, *p));
        is_on
            && !self.lines.iter().any(|(a, b)| {
                turn(from, to, *a) * turn(from, to, *b) < 0.0
                    && turn(*a, *b, from) * turn(*a, *b, to) < 0.0
            })
    }

    /// True when a turned box covers another one.
    pub fn hides_text(&self, center: Point, size: Vec2, angle: f64) -> bool {
        let area = around(center, size, angle);
        self.boxes.iter().any(|b| b.overlaps(area))
    }

    /// True when a turned box on the piece covers lines at most, and no other box.
    pub fn covers_no_box(&self, center: Point, size: Vec2, angle: f64) -> bool {
        let area = around(center, size, angle);
        is_inside(&self.outline, center) && !self.boxes.iter().any(|b| b.overlaps(area))
    }

    /// Takes the space of a line.
    pub fn block(&mut self, line: &[Point]) {
        self.lines.extend(line.windows(2).map(|w| (w[0], w[1])));
    }

    pub fn bounds(&self) -> Rect {
        let first = Rect::from_points(self.outline[0], self.outline[0]);
        self.outline.iter().fold(first, |area, p| area.union_pt(*p))
    }

    fn is_free(&self, area: Rect) -> bool {
        is_inside(&self.outline, area.center())
            && !self.boxes.iter().any(|b| b.overlaps(area))
            && !self.lines.iter().any(|line| crosses(*line, area))
    }

    /// The free place for a box that is closest to a wish, as the center of the box.
    pub fn find(&self, size: Vec2, wish: Point) -> Option<Point> {
        const STEPS: u32 = 48;
        let area = self.bounds();
        let margin = 0.04 * size.x.min(size.y);
        let needed = size + Vec2::new(margin, margin) * 2.0;
        let mut places: Vec<Point> = vec![wish];
        for i in 0..=STEPS {
            for j in 0..=STEPS {
                let share = Vec2::new(f64::from(i), f64::from(j)) / f64::from(STEPS);
                places.push(
                    area.origin() + Vec2::new(share.x * area.width(), share.y * area.height()),
                );
            }
        }
        places.sort_by(|a, b| {
            a.distance_squared(wish)
                .total_cmp(&b.distance_squared(wish))
        });
        places
            .into_iter()
            .find(|p| self.is_free(Rect::from_center_size(*p, needed.to_size())))
    }

    /// A long upright line with free space on both sides, from its lower to its upper end. It is
    /// near the left, where nothing else is put by choice.
    pub fn upright(&self, clear_width: f64) -> Option<(Point, Point)> {
        let area = self.bounds();
        for share in [0.42, 0.32, 0.22, 0.14] {
            let length = (share * area.height()).max(2.5 * clear_width);
            let size = Vec2::new(clear_width, length);
            let wish = area.origin() + Vec2::new(0.2 * area.width(), 0.45 * area.height());
            if let Some(center) = self.find(size, wish) {
                let half = Vec2::new(0.0, length / 2.0);
                // The note is on the left of the line.
                let center = center + Vec2::new(0.25 * clear_width, 0.0);
                return Some((center - half, center + half));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Room {
        let corners = [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)];
        Room::new(corners.map(Point::from).to_vec())
    }

    #[test]
    fn a_box_goes_where_nothing_is() {
        let mut room = square();
        let wish = Point::new(50.0, 50.0);
        let size = Vec2::new(30.0, 20.0);
        assert_eq!(room.find(size, wish), Some(wish));
        room.fill(wish, Vec2::new(10.0, 10.0), 0.0);
        room.block(&[Point::new(0.0, 30.0), Point::new(100.0, 30.0)]);
        let place = room.find(size, wish).unwrap();
        let area = Rect::from_center_size(place, size.to_size());
        assert!(
            !area.overlaps(Rect::new(45.0, 45.0, 55.0, 55.0)),
            "{area:?}"
        );
        assert!(area.y0 > 30.0 || area.y1 < 30.0, "{area:?}");
        assert!(
            area.x0 > 0.0 && area.x1 < 100.0 && area.y1 < 100.0,
            "{area:?}"
        );
        assert_eq!(room.find(Vec2::new(101.0, 5.0), wish), None);
    }

    /// A slanted text is long and thin, and the lines beside it do not matter.
    #[test]
    fn a_slanted_text_crosses_no_line_and_stays_on_the_piece() {
        let mut room = square();
        let size = Vec2::new(40.0, 4.0);
        let slanted = std::f64::consts::FRAC_PI_4;
        let middle = Point::new(50.0, 50.0);
        assert!(room.is_uncrossed(middle, size, slanted));
        room.block(&[Point::new(0.0, 6.0), Point::new(94.0, 100.0)]);
        assert!(room.is_uncrossed(middle, size, slanted), "beside it");
        assert!(!room.is_uncrossed(middle, size, -slanted), "across it");
        assert!(!room.is_uncrossed(Point::new(95.0, 50.0), size, slanted));
    }
}
