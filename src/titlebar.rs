use gpui::{
    AnyElement, App, CursorStyle, Decorations, HitboxBehavior, Hsla, MouseButton, PathBuilder,
    Pixels, Point, ResizeEdge, Size, Tiling, Window, WindowControls, canvas, div, point,
    prelude::*, px, rgb,
};

const RESIZE_INSET: Pixels = px(8.);
const FRAME_BORDER: u32 = 0x2E3036;
const GLYPH_SIZE: f32 = 10.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TitlebarButton {
    Minimize,
    Maximize,
    Close,
}

type Polyline = &'static [(f32, f32)];

impl TitlebarButton {
    pub const ALL: [Self; 3] = [Self::Minimize, Self::Maximize, Self::Close];

    pub fn available(self, controls: WindowControls) -> bool {
        match self {
            Self::Minimize => controls.minimize,
            Self::Maximize => controls.maximize,
            Self::Close => true,
        }
    }

    pub fn run(self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Minimize => window.minimize_window(),
            Self::Maximize => window.zoom_window(),
            Self::Close => cx.quit(),
        }
    }

    /// Line art in a 10x10 box. The shape alone tells the buttons apart, so
    /// none of them depends on color.
    fn glyph(self, maximized: bool) -> &'static [Polyline] {
        match (self, maximized) {
            (Self::Minimize, _) => &[&[(0., 5.), (10., 5.)]],
            (Self::Maximize, false) => &[&[(0., 0.), (10., 0.), (10., 10.), (0., 10.), (0., 0.)]],
            (Self::Maximize, true) => &[
                &[(0., 3.), (7., 3.), (7., 10.), (0., 10.), (0., 3.)],
                &[(3., 3.), (3., 0.), (10., 0.), (10., 7.), (7., 7.)],
            ],
            (Self::Close, _) => &[&[(0., 0.), (10., 10.)], &[(10., 0.), (0., 10.)]],
        }
    }

    pub fn render_glyph(self, maximized: bool, color: Hsla) -> impl IntoElement {
        let lines = self.glyph(maximized);
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                // Half-pixel offset centers a 1px stroke on a device pixel.
                let origin = bounds.origin + point(px(0.5), px(0.5));
                let mut path = PathBuilder::stroke(px(1.));
                for line in lines {
                    let mut points = line.iter().map(|&(x, y)| origin + point(px(x), px(y)));
                    if let Some(first) = points.next() {
                        path.move_to(first);
                        points.for_each(|p| path.line_to(p));
                    }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            },
        )
        .size(px(GLYPH_SIZE + 1.))
    }
}

/// The resize edge under `pos`, or `None` inside the window or on a side the
/// compositor has tiled (a maximized window is tiled on every side).
pub fn resize_edge(
    pos: Point<Pixels>,
    size: Size<Pixels>,
    inset: Pixels,
    tiling: Tiling,
) -> Option<ResizeEdge> {
    let top = !tiling.top && pos.y < inset;
    let bottom = !tiling.bottom && pos.y > size.height - inset;
    let left = !tiling.left && pos.x < inset;
    let right = !tiling.right && pos.x > size.width - inset;
    Some(match (top, bottom, left, right) {
        (true, _, true, _) => ResizeEdge::TopLeft,
        (true, _, _, true) => ResizeEdge::TopRight,
        (_, true, true, _) => ResizeEdge::BottomLeft,
        (_, true, _, true) => ResizeEdge::BottomRight,
        (true, _, _, _) => ResizeEdge::Top,
        (_, true, _, _) => ResizeEdge::Bottom,
        (_, _, true, _) => ResizeEdge::Left,
        (_, _, _, true) => ResizeEdge::Right,
        _ => return None,
    })
}

fn resize_cursor(edge: ResizeEdge) -> CursorStyle {
    match edge {
        ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
        ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
        ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
        ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
    }
}

/// Wraps the app in a transparent resize border when the compositor leaves
/// decorations to us (GNOME on Wayland). Under server decorations it returns
/// `content` unchanged.
pub fn frame(window: &mut Window, content: impl IntoElement) -> AnyElement {
    let Decorations::Client { tiling } = window.window_decorations() else {
        return content.into_any_element();
    };
    window.set_client_inset(RESIZE_INSET);

    let cursor_layer = canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            let edge = resize_edge(
                window.mouse_position(),
                window.viewport_size(),
                RESIZE_INSET,
                tiling,
            );
            if let Some(edge) = edge {
                window.set_cursor_style(resize_cursor(edge), &hitbox);
            }
        },
    )
    .size_full()
    .absolute();

    div()
        .id("window-frame")
        .size_full()
        .child(cursor_layer)
        .when(!tiling.top, |el| el.pt(RESIZE_INSET))
        .when(!tiling.bottom, |el| el.pb(RESIZE_INSET))
        .when(!tiling.left, |el| el.pl(RESIZE_INSET))
        .when(!tiling.right, |el| el.pr(RESIZE_INSET))
        .on_mouse_move(|_, window, _| window.refresh())
        .on_mouse_down(MouseButton::Left, move |e, window, _| {
            let edge = resize_edge(e.position, window.viewport_size(), RESIZE_INSET, tiling);
            if let Some(edge) = edge {
                window.start_window_resize(edge);
            }
        })
        .child(
            div()
                .size_full()
                .cursor(CursorStyle::Arrow)
                .on_mouse_move(|_, _, cx| cx.stop_propagation())
                .when(!tiling.is_tiled(), |el| {
                    el.border_1().border_color(rgb(FRAME_BORDER)).shadow_md()
                })
                .child(content),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    const INSET: Pixels = px(8.);

    fn edge_at(x: f32, y: f32, tiling: Tiling) -> Option<ResizeEdge> {
        resize_edge(point(px(x), px(y)), size(px(400.), px(300.)), INSET, tiling)
    }

    #[test]
    fn corners() {
        let free = Tiling::default();
        assert_eq!(edge_at(2., 2., free), Some(ResizeEdge::TopLeft));
        assert_eq!(edge_at(398., 2., free), Some(ResizeEdge::TopRight));
        assert_eq!(edge_at(2., 298., free), Some(ResizeEdge::BottomLeft));
        assert_eq!(edge_at(398., 298., free), Some(ResizeEdge::BottomRight));
    }

    #[test]
    fn edges() {
        let free = Tiling::default();
        assert_eq!(edge_at(200., 2., free), Some(ResizeEdge::Top));
        assert_eq!(edge_at(200., 298., free), Some(ResizeEdge::Bottom));
        assert_eq!(edge_at(2., 150., free), Some(ResizeEdge::Left));
        assert_eq!(edge_at(398., 150., free), Some(ResizeEdge::Right));
    }

    #[test]
    fn interior_is_not_an_edge() {
        assert_eq!(edge_at(200., 150., Tiling::default()), None);
        assert_eq!(edge_at(8., 8., Tiling::default()), None);
    }

    #[test]
    fn tiled_sides_do_not_resize() {
        assert_eq!(edge_at(2., 2., Tiling::tiled()), None);
        assert_eq!(edge_at(398., 150., Tiling::tiled()), None);
        let left_half = Tiling {
            top: true,
            left: true,
            bottom: true,
            right: false,
        };
        assert_eq!(edge_at(2., 150., left_half), None);
        assert_eq!(edge_at(200., 2., left_half), None);
        assert_eq!(edge_at(398., 2., left_half), Some(ResizeEdge::Right));
    }
}
