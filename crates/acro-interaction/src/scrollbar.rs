use acro_geometry::{Point, Rect, Size};
use acro_style::ScrollbarWidth;

/// Whether scrollbar tracks cover page content or reserve space beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollbarPlacement {
    Overlay,
    ReserveSpace,
}

/// How a pointer press on the track moves the thumb.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollbarTrackClickBehavior {
    Page,
    JumpToPosition,
}

/// Whether a scrollbar axis is shown only for overflow, always, or never.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollbarVisibility {
    #[default]
    Auto,
    Always,
    Never,
}

/// Configurable user-agent scrollbar geometry and pointer behavior.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollbarPolicy {
    placement: ScrollbarPlacement,
    track_click_behavior: ScrollbarTrackClickBehavior,
    thickness: f32,
    thin_thickness: f32,
    minimum_thumb_length: f32,
}

impl ScrollbarPolicy {
    /// Creates a policy from host-selected presentation and interaction values.
    #[must_use]
    pub fn new(
        placement: ScrollbarPlacement,
        track_click_behavior: ScrollbarTrackClickBehavior,
        thickness: f32,
        thin_thickness: f32,
        minimum_thumb_length: f32,
    ) -> Option<Self> {
        (thickness.is_finite()
            && thin_thickness.is_finite()
            && minimum_thumb_length.is_finite()
            && thickness > 0.0
            && thickness <= 128.0
            && thin_thickness > 0.0
            && thin_thickness <= thickness
            && minimum_thumb_length > 0.0)
            .then_some(Self {
                placement,
                track_click_behavior,
                thickness,
                thin_thickness,
                minimum_thumb_length,
            })
    }

    fn thickness_for(self, width: ScrollbarWidth, cross_extent: f32) -> Option<f32> {
        let thickness = match width {
            ScrollbarWidth::Auto => self.thickness,
            ScrollbarWidth::Thin => self.thin_thickness,
            ScrollbarWidth::None => return None,
        };
        Some(thickness.min(cross_extent))
    }
}

/// The axis a scrollbar controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollbarAxis {
    Horizontal,
    Vertical,
}

/// Track and thumb geometry plus the scroll range needed to map pointer input.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollbarGeometry {
    axis: ScrollbarAxis,
    track: Rect,
    thumb: Rect,
    max_scroll_offset: f32,
    page_extent: f32,
    track_click_behavior: ScrollbarTrackClickBehavior,
}

impl ScrollbarGeometry {
    #[must_use]
    pub const fn axis(self) -> ScrollbarAxis {
        self.axis
    }

    #[must_use]
    pub const fn track(self) -> Rect {
        self.track
    }

    #[must_use]
    pub const fn thumb(self) -> Rect {
        self.thumb
    }

    #[must_use]
    pub const fn max_scroll_offset(self) -> f32 {
        self.max_scroll_offset
    }

    #[must_use]
    pub const fn page_extent(self) -> f32 {
        self.page_extent
    }

    /// Maps a pointer drag from its initial point and scroll offset to a bounded scroll offset.
    #[must_use]
    pub fn scroll_offset_for_thumb_drag(
        self,
        pointer_start: Point,
        pointer_current: Point,
        scroll_offset_start: f32,
    ) -> Option<f32> {
        if !point_is_finite(pointer_start)
            || !point_is_finite(pointer_current)
            || !scroll_offset_start.is_finite()
        {
            return None;
        }
        let (pointer_delta, track_extent, thumb_extent) = match self.axis {
            ScrollbarAxis::Horizontal => (
                pointer_current.x - pointer_start.x,
                self.track.size.width,
                self.thumb.size.width,
            ),
            ScrollbarAxis::Vertical => (
                pointer_current.y - pointer_start.y,
                self.track.size.height,
                self.thumb.size.height,
            ),
        };
        let thumb_travel = track_extent - thumb_extent;
        let max_scroll_offset = self.max_scroll_offset;
        if !pointer_delta.is_finite()
            || !track_extent.is_finite()
            || !thumb_travel.is_finite()
            || !max_scroll_offset.is_finite()
            || max_scroll_offset < 0.0
        {
            return None;
        }
        if thumb_travel <= 0.0 || max_scroll_offset == 0.0 {
            return Some(scroll_offset_start.clamp(0.0, max_scroll_offset));
        }
        let delta =
            f64::from(pointer_delta) * f64::from(max_scroll_offset) / f64::from(thumb_travel);
        let next = f64::from(scroll_offset_start) + delta;
        next.is_finite()
            .then_some(next.clamp(0.0, f64::from(max_scroll_offset)) as f32)
    }

    /// Maps a pointer press outside the thumb to a page step or a direct position jump.
    #[must_use]
    pub fn scroll_offset_for_track_click(
        self,
        position: Point,
        current_scroll_offset: f32,
    ) -> Option<f32> {
        if !point_is_finite(position)
            || !current_scroll_offset.is_finite()
            || !self.track.contains(position)
            || self.thumb.contains(position)
            || !self.max_scroll_offset.is_finite()
            || self.max_scroll_offset <= 0.0
        {
            return None;
        }
        let (coordinate, track_start, track_extent, thumb_extent) = match self.axis {
            ScrollbarAxis::Horizontal => (
                position.x,
                self.track.origin.x,
                self.track.size.width,
                self.thumb.size.width,
            ),
            ScrollbarAxis::Vertical => (
                position.y,
                self.track.origin.y,
                self.track.size.height,
                self.thumb.size.height,
            ),
        };
        let current = current_scroll_offset.clamp(0.0, self.max_scroll_offset);
        match self.track_click_behavior {
            ScrollbarTrackClickBehavior::Page => {
                let before_thumb = match self.axis {
                    ScrollbarAxis::Horizontal => coordinate < self.thumb.origin.x,
                    ScrollbarAxis::Vertical => coordinate < self.thumb.origin.y,
                };
                let signed_page = if before_thumb {
                    -self.page_extent
                } else {
                    self.page_extent
                };
                Some((current + signed_page).clamp(0.0, self.max_scroll_offset))
            }
            ScrollbarTrackClickBehavior::JumpToPosition => {
                let thumb_travel = track_extent - thumb_extent;
                if !thumb_travel.is_finite() || thumb_travel <= 0.0 {
                    return Some(current);
                }
                let centered =
                    (coordinate - track_start - thumb_extent * 0.5).clamp(0.0, thumb_travel);
                let ratio = f64::from(centered) / f64::from(thumb_travel);
                let offset = ratio * f64::from(self.max_scroll_offset);
                offset
                    .is_finite()
                    .then_some(offset.clamp(0.0, f64::from(self.max_scroll_offset)) as f32)
            }
        }
    }
}

/// Resolved page viewport and optional scrollbar geometry for both axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollbarLayout {
    pub content_viewport: Rect,
    pub max_scroll_offset: Point,
    pub horizontal: Option<ScrollbarGeometry>,
    pub vertical: Option<ScrollbarGeometry>,
}

/// Calculates viewport scrollbar geometry from page extent and CSS scrollbar width.
///
/// Content extents, viewport geometry, and scroll offsets must use the same logical coordinate
/// space. `scrollbar-width:none` suppresses tracks but preserves the computed scroll range.
#[must_use]
pub fn compute_scrollbar_layout(
    viewport: Rect,
    content_extent: Size,
    scroll_offset: Point,
    width: ScrollbarWidth,
    policy: ScrollbarPolicy,
) -> Option<ScrollbarLayout> {
    compute_scrollbar_layout_with_visibility(
        viewport,
        content_extent,
        scroll_offset,
        width,
        policy,
        ScrollbarVisibility::Auto,
        ScrollbarVisibility::Auto,
    )
}

/// Calculates scrollbar geometry with independent axis visibility policy.
#[must_use]
pub fn compute_scrollbar_layout_with_visibility(
    viewport: Rect,
    content_extent: Size,
    scroll_offset: Point,
    width: ScrollbarWidth,
    policy: ScrollbarPolicy,
    horizontal_visibility: ScrollbarVisibility,
    vertical_visibility: ScrollbarVisibility,
) -> Option<ScrollbarLayout> {
    if !rect_is_finite_nonnegative(viewport)
        || !size_is_finite_nonnegative(content_extent)
        || !point_is_finite(scroll_offset)
        || viewport.size.width <= 0.0
        || viewport.size.height <= 0.0
    {
        return None;
    }

    let bar_thickness = policy.thickness_for(width, viewport.size.width.max(viewport.size.height));
    let Some(bar_thickness) = bar_thickness else {
        return Some(ScrollbarLayout {
            content_viewport: viewport,
            max_scroll_offset: Point::new(
                (content_extent.width - viewport.size.width).max(0.0),
                (content_extent.height - viewport.size.height).max(0.0),
            ),
            horizontal: None,
            vertical: None,
        });
    };

    let horizontal_thickness = bar_thickness.min(viewport.size.height);
    let vertical_thickness = bar_thickness.min(viewport.size.width);
    let mut show_horizontal = scrollbar_axis_visible(
        horizontal_visibility,
        content_extent.width,
        viewport.size.width,
    );
    let mut show_vertical = scrollbar_axis_visible(
        vertical_visibility,
        content_extent.height,
        viewport.size.height,
    );
    if policy.placement == ScrollbarPlacement::ReserveSpace {
        for _ in 0..3 {
            let content_width = (viewport.size.width
                - if show_vertical {
                    vertical_thickness
                } else {
                    0.0
                })
            .max(0.0);
            let content_height = (viewport.size.height
                - if show_horizontal {
                    horizontal_thickness
                } else {
                    0.0
                })
            .max(0.0);
            let next_horizontal =
                scrollbar_axis_visible(horizontal_visibility, content_extent.width, content_width);
            let next_vertical =
                scrollbar_axis_visible(vertical_visibility, content_extent.height, content_height);
            if next_horizontal == show_horizontal && next_vertical == show_vertical {
                break;
            }
            show_horizontal = next_horizontal;
            show_vertical = next_vertical;
        }
    }

    let reserved_vertical = if policy.placement == ScrollbarPlacement::ReserveSpace && show_vertical
    {
        vertical_thickness
    } else {
        0.0
    };
    let reserved_horizontal =
        if policy.placement == ScrollbarPlacement::ReserveSpace && show_horizontal {
            horizontal_thickness
        } else {
            0.0
        };
    let content_viewport = Rect::new(
        viewport.origin.x,
        viewport.origin.y,
        (viewport.size.width - reserved_vertical).max(0.0),
        (viewport.size.height - reserved_horizontal).max(0.0),
    );
    let max_scroll_offset = Point::new(
        (content_extent.width - content_viewport.size.width).max(0.0),
        (content_extent.height - content_viewport.size.height).max(0.0),
    );

    let overlay = policy.placement == ScrollbarPlacement::Overlay;
    let horizontal = if show_horizontal {
        let track_width = if overlay && show_vertical {
            (viewport.size.width - vertical_thickness).max(0.0)
        } else if overlay {
            viewport.size.width
        } else {
            content_viewport.size.width
        };
        let track_y = if overlay {
            viewport.origin.y + viewport.size.height - horizontal_thickness
        } else {
            viewport.origin.y + content_viewport.size.height
        };
        let track = Rect::new(
            viewport.origin.x,
            track_y,
            track_width,
            horizontal_thickness,
        );
        scrollbar_geometry(
            ScrollbarAxis::Horizontal,
            track,
            content_extent.width,
            content_viewport.size.width,
            scroll_offset.x,
            policy.minimum_thumb_length,
            policy.track_click_behavior,
        )
    } else {
        None
    };
    let vertical = if show_vertical {
        let track_height = if overlay && show_horizontal {
            (viewport.size.height - horizontal_thickness).max(0.0)
        } else if overlay {
            viewport.size.height
        } else {
            content_viewport.size.height
        };
        let track_x = if overlay {
            viewport.origin.x + viewport.size.width - vertical_thickness
        } else {
            viewport.origin.x + content_viewport.size.width
        };
        let track = Rect::new(track_x, viewport.origin.y, vertical_thickness, track_height);
        scrollbar_geometry(
            ScrollbarAxis::Vertical,
            track,
            content_extent.height,
            content_viewport.size.height,
            scroll_offset.y,
            policy.minimum_thumb_length,
            policy.track_click_behavior,
        )
    } else {
        None
    };

    Some(ScrollbarLayout {
        content_viewport,
        max_scroll_offset,
        horizontal,
        vertical,
    })
}

const fn scrollbar_axis_visible(
    visibility: ScrollbarVisibility,
    content_extent: f32,
    viewport_extent: f32,
) -> bool {
    match visibility {
        ScrollbarVisibility::Auto => content_extent > viewport_extent,
        ScrollbarVisibility::Always => true,
        ScrollbarVisibility::Never => false,
    }
}

fn scrollbar_geometry(
    axis: ScrollbarAxis,
    track: Rect,
    content_extent: f32,
    viewport_extent: f32,
    scroll_offset: f32,
    minimum_thumb_length: f32,
    track_click_behavior: ScrollbarTrackClickBehavior,
) -> Option<ScrollbarGeometry> {
    let (track_extent, track_origin) = match axis {
        ScrollbarAxis::Horizontal => (track.size.width, track.origin.x),
        ScrollbarAxis::Vertical => (track.size.height, track.origin.y),
    };
    let max_scroll_offset = (content_extent - viewport_extent).max(0.0);
    if !rect_is_finite_nonnegative(track)
        || track_extent <= 0.0
        || !max_scroll_offset.is_finite()
        || !scroll_offset.is_finite()
    {
        return None;
    }
    let thumb_extent = if max_scroll_offset == 0.0 {
        track_extent
    } else {
        (f64::from(track_extent) * f64::from(viewport_extent) / f64::from(content_extent))
            .max(f64::from(minimum_thumb_length))
            .min(f64::from(track_extent)) as f32
    };
    let thumb_travel = track_extent - thumb_extent;
    let normalized_scroll = if max_scroll_offset == 0.0 {
        0.0
    } else {
        f64::from(scroll_offset.clamp(0.0, max_scroll_offset)) / f64::from(max_scroll_offset)
    };
    let thumb_origin = f64::from(track_origin) + f64::from(thumb_travel) * normalized_scroll;
    if !thumb_extent.is_finite() || !thumb_origin.is_finite() {
        return None;
    }
    let thumb = match axis {
        ScrollbarAxis::Horizontal => Rect::new(
            thumb_origin as f32,
            track.origin.y,
            thumb_extent,
            track.size.height,
        ),
        ScrollbarAxis::Vertical => Rect::new(
            track.origin.x,
            thumb_origin as f32,
            track.size.width,
            thumb_extent,
        ),
    };
    Some(ScrollbarGeometry {
        axis,
        track,
        thumb,
        max_scroll_offset,
        page_extent: viewport_extent,
        track_click_behavior,
    })
}

fn rect_is_finite_nonnegative(rect: Rect) -> bool {
    rect.origin.x.is_finite()
        && rect.origin.y.is_finite()
        && rect.size.width.is_finite()
        && rect.size.height.is_finite()
        && rect.size.width >= 0.0
        && rect.size.height >= 0.0
        && (rect.origin.x + rect.size.width).is_finite()
        && (rect.origin.y + rect.size.height).is_finite()
}

fn size_is_finite_nonnegative(size: Size) -> bool {
    size.width.is_finite() && size.height.is_finite() && size.width >= 0.0 && size.height >= 0.0
}

fn point_is_finite(point: Point) -> bool {
    point.x.is_finite() && point.y.is_finite()
}

#[cfg(test)]
mod tests {
    use acro_geometry::{Point, Rect, Size};
    use acro_style::ScrollbarWidth;

    use super::{
        ScrollbarAxis, ScrollbarPlacement, ScrollbarPolicy, ScrollbarTrackClickBehavior,
        ScrollbarVisibility, compute_scrollbar_layout, compute_scrollbar_layout_with_visibility,
    };

    fn policy(
        placement: ScrollbarPlacement,
        track_click: ScrollbarTrackClickBehavior,
    ) -> ScrollbarPolicy {
        ScrollbarPolicy::new(placement, track_click, 10.0, 6.0, 20.0).unwrap()
    }

    #[test]
    fn overlay_scrollbars_cover_the_viewport_without_changing_page_range() {
        let layout = compute_scrollbar_layout(
            Rect::new(5.0, 7.0, 100.0, 100.0),
            Size::new(100.0, 400.0),
            Point::new(0.0, 150.0),
            ScrollbarWidth::Auto,
            policy(
                ScrollbarPlacement::Overlay,
                ScrollbarTrackClickBehavior::Page,
            ),
        )
        .unwrap();

        assert_eq!(layout.content_viewport, Rect::new(5.0, 7.0, 100.0, 100.0));
        assert_eq!(layout.max_scroll_offset, Point::new(0.0, 300.0));
        let vertical = layout.vertical.unwrap();
        assert_eq!(vertical.axis(), ScrollbarAxis::Vertical);
        assert_eq!(vertical.track(), Rect::new(95.0, 7.0, 10.0, 100.0));
        assert_eq!(vertical.thumb(), Rect::new(95.0, 44.5, 10.0, 25.0));
        assert!(layout.horizontal.is_none());
    }

    #[test]
    fn reserved_scrollbars_can_induce_the_other_axis_and_reduce_the_viewport() {
        let layout = compute_scrollbar_layout(
            Rect::new(0.0, 0.0, 100.0, 100.0),
            Size::new(100.0, 101.0),
            Point::default(),
            ScrollbarWidth::Auto,
            policy(
                ScrollbarPlacement::ReserveSpace,
                ScrollbarTrackClickBehavior::Page,
            ),
        )
        .unwrap();

        assert_eq!(layout.content_viewport, Rect::new(0.0, 0.0, 90.0, 90.0));
        assert_eq!(layout.max_scroll_offset, Point::new(10.0, 11.0));
        assert_eq!(
            layout.vertical.unwrap().track(),
            Rect::new(90.0, 0.0, 10.0, 90.0)
        );
        assert_eq!(
            layout.horizontal.unwrap().track(),
            Rect::new(0.0, 90.0, 90.0, 10.0)
        );
    }

    #[test]
    fn none_hides_bars_but_does_not_remove_scroll_range() {
        let viewport = Rect::new(0.0, 0.0, 100.0, 50.0);
        let layout = compute_scrollbar_layout(
            viewport,
            Size::new(300.0, 250.0),
            Point::default(),
            ScrollbarWidth::None,
            policy(
                ScrollbarPlacement::ReserveSpace,
                ScrollbarTrackClickBehavior::Page,
            ),
        )
        .unwrap();

        assert_eq!(layout.content_viewport, viewport);
        assert_eq!(layout.max_scroll_offset, Point::new(200.0, 200.0));
        assert!(layout.horizontal.is_none());
        assert!(layout.vertical.is_none());
    }

    #[test]
    fn thin_width_and_track_click_policy_are_configurable() {
        let layout = compute_scrollbar_layout(
            Rect::new(0.0, 0.0, 100.0, 100.0),
            Size::new(100.0, 400.0),
            Point::new(0.0, 100.0),
            ScrollbarWidth::Thin,
            policy(
                ScrollbarPlacement::Overlay,
                ScrollbarTrackClickBehavior::JumpToPosition,
            ),
        )
        .unwrap();
        let vertical = layout.vertical.unwrap();

        assert_eq!(vertical.track().size.width, 6.0);
        assert_eq!(
            vertical.scroll_offset_for_track_click(Point::new(97.0, 90.0), 100.0),
            Some(300.0)
        );
        assert_eq!(
            vertical.scroll_offset_for_thumb_drag(
                Point::new(97.0, vertical.thumb().origin.y + 10.0),
                Point::new(97.0, vertical.thumb().origin.y + 20.0),
                100.0,
            ),
            Some(140.0)
        );
    }

    #[test]
    fn page_track_clicks_move_one_viewport_and_ignore_the_thumb() {
        let vertical = compute_scrollbar_layout(
            Rect::new(0.0, 0.0, 100.0, 100.0),
            Size::new(100.0, 400.0),
            Point::new(0.0, 100.0),
            ScrollbarWidth::Auto,
            policy(
                ScrollbarPlacement::Overlay,
                ScrollbarTrackClickBehavior::Page,
            ),
        )
        .unwrap()
        .vertical
        .unwrap();

        assert_eq!(
            vertical.scroll_offset_for_track_click(Point::new(95.0, 10.0), 100.0),
            Some(0.0)
        );
        assert_eq!(
            vertical.scroll_offset_for_track_click(Point::new(95.0, 80.0), 100.0),
            Some(200.0)
        );
        assert_eq!(
            vertical.scroll_offset_for_track_click(
                Point::new(95.0, vertical.thumb().origin.y + 2.0),
                100.0,
            ),
            None
        );
    }

    #[test]
    fn invalid_dimensions_or_policy_values_are_rejected() {
        assert!(
            ScrollbarPolicy::new(
                ScrollbarPlacement::Overlay,
                ScrollbarTrackClickBehavior::Page,
                10.0,
                11.0,
                20.0,
            )
            .is_none()
        );
        assert!(
            compute_scrollbar_layout(
                Rect::new(0.0, 0.0, f32::NAN, 100.0),
                Size::new(100.0, 200.0),
                Point::default(),
                ScrollbarWidth::Auto,
                policy(
                    ScrollbarPlacement::Overlay,
                    ScrollbarTrackClickBehavior::Page,
                ),
            )
            .is_none()
        );
    }

    #[test]
    fn axis_visibility_preserves_ranges_and_can_force_a_full_thumb_track() {
        let viewport = Rect::new(0.0, 0.0, 100.0, 80.0);
        let policy = policy(
            ScrollbarPlacement::Overlay,
            ScrollbarTrackClickBehavior::Page,
        );
        let hidden = compute_scrollbar_layout_with_visibility(
            viewport,
            Size::new(240.0, 200.0),
            Point::default(),
            ScrollbarWidth::Auto,
            policy,
            ScrollbarVisibility::Never,
            ScrollbarVisibility::Auto,
        )
        .unwrap();
        assert_eq!(hidden.max_scroll_offset, Point::new(140.0, 120.0));
        assert!(hidden.horizontal.is_none());
        assert!(hidden.vertical.is_some());

        let forced = compute_scrollbar_layout_with_visibility(
            viewport,
            Size::new(100.0, 40.0),
            Point::default(),
            ScrollbarWidth::Auto,
            policy,
            ScrollbarVisibility::Always,
            ScrollbarVisibility::Never,
        )
        .unwrap();
        let horizontal = forced.horizontal.unwrap();
        assert_eq!(forced.max_scroll_offset, Point::default());
        assert_eq!(horizontal.thumb(), horizontal.track());
        assert!(forced.vertical.is_none());
        assert_eq!(
            horizontal.scroll_offset_for_track_click(
                Point::new(
                    horizontal.track().origin.x + 1.0,
                    horizontal.track().origin.y + 1.0
                ),
                0.0,
            ),
            None
        );

        let no_scrollbar = compute_scrollbar_layout_with_visibility(
            viewport,
            Size::new(100.0, 40.0),
            Point::default(),
            ScrollbarWidth::None,
            policy,
            ScrollbarVisibility::Always,
            ScrollbarVisibility::Always,
        )
        .unwrap();
        assert!(no_scrollbar.horizontal.is_none());
        assert!(no_scrollbar.vertical.is_none());
    }
}
