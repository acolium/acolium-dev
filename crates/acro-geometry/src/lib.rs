#![forbid(unsafe_code)]
//! Backend-neutral CSS-pixel geometry.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    #[must_use]
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub origin: Point,
    pub size: Size,
}

impl Rect {
    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            origin: Point::new(x, y),
            size: Size::new(width, height),
        }
    }

    #[must_use]
    pub fn contains(self, point: Point) -> bool {
        point.x >= self.origin.x
            && point.y >= self.origin.y
            && point.x < self.origin.x + self.size.width
            && point.y < self.origin.y + self.size.height
    }

    #[must_use]
    pub fn intersection(self, other: Self) -> Option<Self> {
        let self_right = self.origin.x + self.size.width;
        let self_bottom = self.origin.y + self.size.height;
        let other_right = other.origin.x + other.size.width;
        let other_bottom = other.origin.y + other.size.height;
        if !self.origin.x.is_finite()
            || !self.origin.y.is_finite()
            || !self.size.width.is_finite()
            || !self.size.height.is_finite()
            || !other.origin.x.is_finite()
            || !other.origin.y.is_finite()
            || !other.size.width.is_finite()
            || !other.size.height.is_finite()
            || !self_right.is_finite()
            || !self_bottom.is_finite()
            || !other_right.is_finite()
            || !other_bottom.is_finite()
        {
            return None;
        }
        let left = self.origin.x.max(other.origin.x);
        let top = self.origin.y.max(other.origin.y);
        let right = self_right.min(other_right);
        let bottom = self_bottom.min(other_bottom);
        let width = right - left;
        let height = bottom - top;
        (left.is_finite()
            && top.is_finite()
            && width.is_finite()
            && height.is_finite()
            && width > 0.0
            && height > 0.0)
            .then_some(Self::new(left, top, width, height))
    }
}

#[cfg(test)]
mod tests {
    use super::{Point, Rect};

    #[test]
    fn rect_uses_half_open_bounds() {
        let rect = Rect::new(10.0, 20.0, 30.0, 40.0);
        assert!(rect.contains(Point::new(10.0, 20.0)));
        assert!(!rect.contains(Point::new(40.0, 60.0)));
    }

    #[test]
    fn rect_intersection_returns_only_positive_finite_area() {
        let first = Rect::new(2.0, 3.0, 8.0, 9.0);
        let second = Rect::new(7.0, 1.0, 6.0, 5.0);
        assert_eq!(
            first.intersection(second),
            Some(Rect::new(7.0, 3.0, 3.0, 3.0))
        );
        assert_eq!(first.intersection(Rect::new(10.0, 3.0, 1.0, 1.0)), None);
        assert_eq!(first.intersection(Rect::new(3.0, 4.0, 0.0, 2.0)), None);
    }
}
