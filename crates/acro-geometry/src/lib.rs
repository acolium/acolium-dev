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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClipAxes {
    pub x: bool,
    pub y: bool,
}

impl ClipAxes {
    pub const NONE: Self = Self { x: false, y: false };
    pub const X: Self = Self { x: true, y: false };
    pub const Y: Self = Self { x: false, y: true };
    pub const BOTH: Self = Self { x: true, y: true };
}

/// A rectangular clip that can constrain either axis independently.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisClip {
    pub rect: Rect,
    pub axes: ClipAxes,
}

impl AxisClip {
    #[must_use]
    pub const fn new(rect: Rect, axes: ClipAxes) -> Self {
        Self { rect, axes }
    }

    #[must_use]
    pub const fn both(rect: Rect) -> Self {
        Self::new(rect, ClipAxes::BOTH)
    }

    #[must_use]
    pub fn contains(self, point: Point) -> bool {
        axis_contains(
            self.rect.origin.x,
            self.rect.size.width,
            point.x,
            self.axes.x,
        ) && axis_contains(
            self.rect.origin.y,
            self.rect.size.height,
            point.y,
            self.axes.y,
        )
    }

    #[must_use]
    pub fn intersect_rect(self, rect: Rect) -> Option<Rect> {
        let mut result = rect;
        if self.axes.x {
            let (origin, extent) = intersect_axis(
                result.origin.x,
                result.size.width,
                self.rect.origin.x,
                self.rect.size.width,
            )?;
            result.origin.x = origin;
            result.size.width = extent;
        }
        if self.axes.y {
            let (origin, extent) = intersect_axis(
                result.origin.y,
                result.size.height,
                self.rect.origin.y,
                self.rect.size.height,
            )?;
            result.origin.y = origin;
            result.size.height = extent;
        }
        Some(result)
    }

    #[must_use]
    pub fn is_empty(self) -> bool {
        self.axes.x && axis_is_empty(self.rect.origin.x, self.rect.size.width)
            || self.axes.y && axis_is_empty(self.rect.origin.y, self.rect.size.height)
    }

    #[must_use]
    pub fn intersection_or_empty(self, other: Self) -> Self {
        let axes = ClipAxes {
            x: self.axes.x || other.axes.x,
            y: self.axes.y || other.axes.y,
        };
        let mut rect = self.rect;
        if self.axes.x && other.axes.x {
            let origin = self.rect.origin.x.max(other.rect.origin.x);
            let end = (self.rect.origin.x + self.rect.size.width)
                .min(other.rect.origin.x + other.rect.size.width);
            rect.origin.x = origin;
            rect.size.width = (end - origin).max(0.0);
        } else if other.axes.x {
            rect.origin.x = other.rect.origin.x;
            rect.size.width = other.rect.size.width;
        }
        if self.axes.y && other.axes.y {
            let origin = self.rect.origin.y.max(other.rect.origin.y);
            let end = (self.rect.origin.y + self.rect.size.height)
                .min(other.rect.origin.y + other.rect.size.height);
            rect.origin.y = origin;
            rect.size.height = (end - origin).max(0.0);
        } else if other.axes.y {
            rect.origin.y = other.rect.origin.y;
            rect.size.height = other.rect.size.height;
        }
        Self::new(rect, axes)
    }

    #[must_use]
    pub fn intersection(self, other: Self) -> Option<Self> {
        let intersection = self.intersection_or_empty(other);
        (!intersection.is_empty()).then_some(intersection)
    }
}

fn axis_contains(origin: f32, extent: f32, point: f32, constrained: bool) -> bool {
    !constrained
        || (origin.is_finite()
            && extent.is_finite()
            && extent > 0.0
            && point.is_finite()
            && (origin + extent).is_finite()
            && point >= origin
            && point < origin + extent)
}

fn axis_is_empty(origin: f32, extent: f32) -> bool {
    !origin.is_finite() || !extent.is_finite() || extent <= 0.0 || !(origin + extent).is_finite()
}

fn intersect_axis(
    first_origin: f32,
    first_extent: f32,
    second_origin: f32,
    second_extent: f32,
) -> Option<(f32, f32)> {
    let first_end = first_origin + first_extent;
    let second_end = second_origin + second_extent;
    if !first_origin.is_finite()
        || !first_extent.is_finite()
        || !second_origin.is_finite()
        || !second_extent.is_finite()
        || !first_end.is_finite()
        || !second_end.is_finite()
    {
        return None;
    }
    let origin = first_origin.max(second_origin);
    let extent = first_end.min(second_end) - origin;
    (origin.is_finite() && extent.is_finite() && extent > 0.0).then_some((origin, extent))
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CornerRadius {
    pub x: f32,
    pub y: f32,
}

impl CornerRadius {
    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(transparent)]
pub struct CornerMask(u8);

impl CornerMask {
    const TOP_LEFT: Self = Self(1 << 0);
    const TOP_RIGHT: Self = Self(1 << 1);
    const BOTTOM_RIGHT: Self = Self(1 << 2);
    const BOTTOM_LEFT: Self = Self(1 << 3);
    pub const NONE: Self = Self(0);
    pub const ALL: Self = Self(0b1111);

    #[must_use]
    pub const fn new(
        top_left: bool,
        top_right: bool,
        bottom_right: bool,
        bottom_left: bool,
    ) -> Self {
        Self(
            (top_left as u8)
                | ((top_right as u8) << 1)
                | ((bottom_right as u8) << 2)
                | ((bottom_left as u8) << 3),
        )
    }

    const fn contains(self, corner: Self) -> bool {
        self.0 & corner.0 != 0
    }

    #[must_use]
    pub const fn includes_left_side(self) -> bool {
        self.contains(Self::TOP_LEFT) && self.contains(Self::BOTTOM_LEFT)
    }

    #[must_use]
    pub const fn includes_right_side(self) -> bool {
        self.contains(Self::TOP_RIGHT) && self.contains(Self::BOTTOM_RIGHT)
    }
}

/// A rounded border box with top-left, top-right, bottom-right, and bottom-left corners.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RoundedRect {
    pub rect: Rect,
    pub top_left: CornerRadius,
    pub top_right: CornerRadius,
    pub bottom_right: CornerRadius,
    pub bottom_left: CornerRadius,
}

impl RoundedRect {
    #[must_use]
    pub fn uniform(rect: Rect, radius: f32) -> Self {
        Self::uniform_masked(rect, radius, CornerMask::ALL)
    }

    #[must_use]
    pub fn uniform_masked(rect: Rect, radius: f32, corners: CornerMask) -> Self {
        Self::circular_masked(rect, [radius; 4], corners)
    }

    #[must_use]
    pub fn circular_masked(rect: Rect, radii: [f32; 4], corners: CornerMask) -> Self {
        Self::masked(
            rect,
            [
                masked_radius(radii[0], corners.contains(CornerMask::TOP_LEFT)),
                masked_radius(radii[1], corners.contains(CornerMask::TOP_RIGHT)),
                masked_radius(radii[2], corners.contains(CornerMask::BOTTOM_RIGHT)),
                masked_radius(radii[3], corners.contains(CornerMask::BOTTOM_LEFT)),
            ],
            CornerMask::ALL,
        )
    }

    /// Creates a rounded rectangle after disabling selected corners and proportionally reducing
    /// any remaining overlapping corner radii.
    #[must_use]
    pub fn masked(rect: Rect, radii: [CornerRadius; 4], corners: CornerMask) -> Self {
        Self::normalized(
            rect,
            [
                masked_ellipse(radii[0], corners.contains(CornerMask::TOP_LEFT)),
                masked_ellipse(radii[1], corners.contains(CornerMask::TOP_RIGHT)),
                masked_ellipse(radii[2], corners.contains(CornerMask::BOTTOM_RIGHT)),
                masked_ellipse(radii[3], corners.contains(CornerMask::BOTTOM_LEFT)),
            ],
        )
    }

    /// Creates a rounded rectangle after proportionally reducing overlapping corners.
    #[must_use]
    pub fn normalized(rect: Rect, radii: [CornerRadius; 4]) -> Self {
        let [top_left, top_right, bottom_right, bottom_left] = radii.map(|radius| {
            CornerRadius::new(
                if radius.x.is_finite() {
                    radius.x.max(0.0)
                } else {
                    0.0
                },
                if radius.y.is_finite() {
                    radius.y.max(0.0)
                } else {
                    0.0
                },
            )
        });
        let width = if rect.size.width.is_finite() {
            f64::from(rect.size.width.max(0.0))
        } else {
            0.0
        };
        let height = if rect.size.height.is_finite() {
            f64::from(rect.size.height.max(0.0))
        } else {
            0.0
        };
        let factor = [
            normalization_factor(width, f64::from(top_left.x) + f64::from(top_right.x)),
            normalization_factor(width, f64::from(bottom_left.x) + f64::from(bottom_right.x)),
            normalization_factor(height, f64::from(top_left.y) + f64::from(bottom_left.y)),
            normalization_factor(height, f64::from(top_right.y) + f64::from(bottom_right.y)),
        ]
        .into_iter()
        .fold(1.0_f64, f64::min) as f32;
        let scale = |radius: CornerRadius| CornerRadius::new(radius.x * factor, radius.y * factor);

        Self {
            rect,
            top_left: scale(top_left),
            top_right: scale(top_right),
            bottom_right: scale(bottom_right),
            bottom_left: scale(bottom_left),
        }
    }

    /// Insets the border box and derives each inner corner from its adjacent border widths.
    #[must_use]
    pub fn inset(self, [top, right, bottom, left]: [f32; 4]) -> Self {
        let [top, right, bottom, left] = [top, right, bottom, left].map(|value| {
            if value.is_finite() {
                value.max(0.0)
            } else {
                0.0
            }
        });
        let rect = Rect::new(
            self.rect.origin.x + left,
            self.rect.origin.y + top,
            (self.rect.size.width - left - right).max(0.0),
            (self.rect.size.height - top - bottom).max(0.0),
        );
        Self::normalized(
            rect,
            [
                CornerRadius::new(
                    (self.top_left.x - left).max(0.0),
                    (self.top_left.y - top).max(0.0),
                ),
                CornerRadius::new(
                    (self.top_right.x - right).max(0.0),
                    (self.top_right.y - top).max(0.0),
                ),
                CornerRadius::new(
                    (self.bottom_right.x - right).max(0.0),
                    (self.bottom_right.y - bottom).max(0.0),
                ),
                CornerRadius::new(
                    (self.bottom_left.x - left).max(0.0),
                    (self.bottom_left.y - bottom).max(0.0),
                ),
            ],
        )
    }

    #[must_use]
    pub fn contains(self, point: Point) -> bool {
        let right = self.rect.origin.x + self.rect.size.width;
        let bottom = self.rect.origin.y + self.rect.size.height;
        if !point.x.is_finite()
            || !point.y.is_finite()
            || !self.rect.origin.x.is_finite()
            || !self.rect.origin.y.is_finite()
            || !self.rect.size.width.is_finite()
            || !self.rect.size.height.is_finite()
            || !right.is_finite()
            || !bottom.is_finite()
            || !self.rect.contains(point)
        {
            return false;
        }

        let x = point.x;
        let y = point.y;
        if x < self.rect.origin.x + self.top_left.x && y < self.rect.origin.y + self.top_left.y {
            return ellipse_contains(
                x,
                y,
                self.rect.origin.x + self.top_left.x,
                self.rect.origin.y + self.top_left.y,
                self.top_left,
            );
        }
        if x >= right - self.top_right.x && y < self.rect.origin.y + self.top_right.y {
            return ellipse_contains(
                x,
                y,
                right - self.top_right.x,
                self.rect.origin.y + self.top_right.y,
                self.top_right,
            );
        }
        if x >= right - self.bottom_right.x && y >= bottom - self.bottom_right.y {
            return ellipse_contains(
                x,
                y,
                right - self.bottom_right.x,
                bottom - self.bottom_right.y,
                self.bottom_right,
            );
        }
        if x < self.rect.origin.x + self.bottom_left.x && y >= bottom - self.bottom_left.y {
            return ellipse_contains(
                x,
                y,
                self.rect.origin.x + self.bottom_left.x,
                bottom - self.bottom_left.y,
                self.bottom_left,
            );
        }
        true
    }
}

fn masked_radius(radius: f32, enabled: bool) -> CornerRadius {
    let radius = if enabled { radius } else { 0.0 };
    CornerRadius::new(radius, radius)
}

fn masked_ellipse(radius: CornerRadius, enabled: bool) -> CornerRadius {
    if enabled {
        radius
    } else {
        CornerRadius::default()
    }
}

fn normalization_factor(edge: f64, sum: f64) -> f64 {
    if sum > 0.0 {
        (edge / sum).min(1.0)
    } else {
        1.0
    }
}

fn ellipse_contains(x: f32, y: f32, center_x: f32, center_y: f32, radius: CornerRadius) -> bool {
    if radius.x <= 0.0 || radius.y <= 0.0 {
        return true;
    }
    let dx = f64::from((x - center_x) / radius.x);
    let dy = f64::from((y - center_y) / radius.y);
    dx * dx + dy * dy <= 1.0
}

#[cfg(test)]
mod tests {
    use super::{AxisClip, ClipAxes, CornerMask, CornerRadius, Point, Rect, RoundedRect};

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

    #[test]
    fn axis_clip_limits_only_its_selected_axis() {
        let clip = AxisClip::new(Rect::new(10.0, 20.0, 30.0, 40.0), ClipAxes::X);
        assert!(clip.contains(Point::new(10.0, -500.0)));
        assert!(clip.contains(Point::new(39.0, 900.0)));
        assert!(!clip.contains(Point::new(40.0, 30.0)));
        assert_eq!(
            clip.intersect_rect(Rect::new(15.0, -100.0, 40.0, 900.0)),
            Some(Rect::new(15.0, -100.0, 25.0, 900.0))
        );
    }

    #[test]
    fn axis_clip_intersection_combines_independent_bounds() {
        let horizontal = AxisClip::new(Rect::new(10.0, 100.0, 40.0, 1.0), ClipAxes::X);
        let vertical = AxisClip::new(Rect::new(-100.0, 20.0, 1.0, 30.0), ClipAxes::Y);
        assert_eq!(
            horizontal.intersection(vertical),
            Some(AxisClip::both(Rect::new(10.0, 20.0, 40.0, 30.0)))
        );
        assert_eq!(
            horizontal.intersection(AxisClip::new(Rect::new(50.0, 0.0, 10.0, 1.0), ClipAxes::X)),
            None
        );
        let empty = horizontal
            .intersection_or_empty(AxisClip::new(Rect::new(50.0, 0.0, 10.0, 1.0), ClipAxes::X));
        assert!(empty.is_empty());
        assert!(!empty.contains(Point::new(55.0, 0.5)));
    }

    #[test]
    fn uniform_radius_is_normalized_to_the_smaller_box_dimension() {
        let rounded = RoundedRect::uniform(Rect::new(0.0, 0.0, 60.0, 20.0), 40.0);

        assert_eq!(rounded.top_left, CornerRadius::new(10.0, 10.0));
        assert_eq!(rounded.bottom_right, CornerRadius::new(10.0, 10.0));
    }

    #[test]
    fn normalization_scales_all_corners_by_the_tightest_edge_pair() {
        let rounded = RoundedRect::normalized(
            Rect::new(0.0, 0.0, 30.0, 15.0),
            [
                CornerRadius::new(18.0, 12.0),
                CornerRadius::new(22.0, 12.0),
                CornerRadius::new(22.0, 8.0),
                CornerRadius::new(18.0, 8.0),
            ],
        );

        assert_eq!(rounded.top_left, CornerRadius::new(13.5, 9.0));
        assert_eq!(rounded.top_right, CornerRadius::new(16.5, 9.0));
        assert_eq!(rounded.bottom_left, CornerRadius::new(13.5, 6.0));
        assert_eq!(rounded.bottom_right, CornerRadius::new(16.5, 6.0));
    }

    #[test]
    fn elliptical_corner_contains_points_against_both_radius_axes() {
        let rounded = RoundedRect::masked(
            Rect::new(0.0, 0.0, 100.0, 50.0),
            [
                CornerRadius::new(20.0, 10.0),
                CornerRadius::new(0.0, 0.0),
                CornerRadius::new(0.0, 0.0),
                CornerRadius::new(0.0, 0.0),
            ],
            CornerMask::ALL,
        );

        assert!(rounded.contains(Point::new(5.0, 5.0)));
        assert!(!rounded.contains(Point::new(1.0, 1.0)));
        assert!(rounded.contains(Point::new(21.0, 1.0)));
    }

    #[test]
    fn inset_subtracts_the_adjacent_border_widths_per_corner() {
        let outer = RoundedRect::uniform(Rect::new(10.0, 20.0, 60.0, 40.0), 12.0);
        let inner = outer.inset([2.0, 4.0, 6.0, 1.0]);

        assert_eq!(inner.rect, Rect::new(11.0, 22.0, 55.0, 32.0));
        assert_eq!(inner.top_left, CornerRadius::new(11.0, 10.0));
        assert_eq!(inner.top_right, CornerRadius::new(8.0, 10.0));
        assert_eq!(inner.bottom_right, CornerRadius::new(8.0, 6.0));
        assert_eq!(inner.bottom_left, CornerRadius::new(11.0, 6.0));
    }

    #[test]
    fn rounded_contains_rejects_points_outside_the_corner_ellipse() {
        let rounded = RoundedRect::uniform(Rect::new(0.0, 0.0, 40.0, 20.0), 10.0);

        assert!(!rounded.contains(Point::new(1.0, 1.0)));
        assert!(rounded.contains(Point::new(7.0, 1.0)));
        assert!(rounded.contains(Point::new(20.0, 10.0)));
        assert!(!rounded.contains(Point::new(40.0, 10.0)));
    }

    #[test]
    fn masked_uniform_radius_keeps_unselected_corners_square() {
        let rounded = RoundedRect::uniform_masked(
            Rect::new(0.0, 0.0, 40.0, 20.0),
            8.0,
            CornerMask::new(true, false, false, true),
        );

        assert!(!rounded.contains(Point::new(1.0, 1.0)));
        assert!(rounded.contains(Point::new(39.0, 1.0)));
        assert!(rounded.contains(Point::new(39.0, 19.0)));
        assert!(!rounded.contains(Point::new(1.0, 19.0)));
    }

    #[test]
    fn circular_radii_keep_each_corner_independent() {
        let rounded = RoundedRect::circular_masked(
            Rect::new(0.0, 0.0, 40.0, 20.0),
            [10.0, 0.0, 4.0, 6.0],
            CornerMask::ALL,
        );

        assert!(!rounded.contains(Point::new(1.0, 1.0)));
        assert!(rounded.contains(Point::new(39.0, 1.0)));
        assert!(!rounded.contains(Point::new(39.0, 19.0)));
        assert!(!rounded.contains(Point::new(1.0, 19.0)));
    }
}
