//! What is around the window on each system. Windows gives us the whole window and still moves and
//! sizes it. macOS keeps its own round buttons over our title bar. On Linux the window can be
//! without any border of the system, and then everything is ours.

use gpui::{
    BoxShadow, Context, CursorStyle, Decorations, Div, HitboxBehavior, MouseButton, MouseDownEvent,
    MouseUpEvent, Pixels, Point, ResizeEdge, Role, Size, Stateful, TitlebarOptions, Window,
    WindowControlArea, canvas, div, point, prelude::*, px, rgb,
};

use super::{Drag, EDGE, GROOVE, Panel, parts};

const HEIGHT: f32 = 44.;
/// The shadow around the window on Linux, where the mouse sizes it.
const BORDER: Pixels = px(10.);
const ROUND: Pixels = px(10.);

pub fn options() -> TitlebarOptions {
    TitlebarOptions {
        title: Some("Labor Scope".into()),
        // Linux has no such thing, and goes by the decorations.
        appears_transparent: true,
        // In the middle of our title bar.
        traffic_light_position: Some(point(px(16.), px(15.))),
    }
}

/// Where the title starts: on a Mac after the buttons of the system.
pub fn before_title(window: &Window) -> f32 {
    if cfg!(target_os = "macos") && !window.is_fullscreen() { 86. } else { 18. }
}

pub fn title_bar() -> Div {
    div().flex().flex_none().items_center().h(px(HEIGHT))
}

/// A part of the title bar that moves the window.
pub fn handle(cx: &mut Context<Panel>) -> Div {
    let handle = div().window_control_area(WindowControlArea::Drag);
    if cfg!(windows) {
        return handle;
    }
    handle
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|panel, event: &MouseDownEvent, window, _| {
                if event.click_count != 2 {
                    panel.drag = Some(Drag::Window);
                } else if cfg!(target_os = "macos") {
                    window.titlebar_double_click();
                } else {
                    window.zoom_window();
                }
            }),
        )
        .on_mouse_up(MouseButton::Right, |event: &MouseUpEvent, window, _| {
            window.show_window_menu(event.position);
        })
}

/// Minimize, maximize and close, where the system has no such buttons itself.
pub fn buttons(window: &Window) -> Option<Div> {
    if !cfg!(windows) && !matches!(window.window_decorations(), Decorations::Client { .. }) {
        return None;
    }
    let button = |name: &'static str, sign, area, hover: u32, press: fn(&mut Window)| {
        div()
            .id(name)
            .window_control_area(area)
            .role(Role::Button)
            .aria_label(name)
            .w(px(46.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .hover(move |s| s.bg(rgb(hover)))
            .child(parts::sign(sign))
            // Windows does it itself.
            .when(!cfg!(windows), |s| s.on_click(move |_, window, _| press(window)))
    };
    let can = window.window_controls();
    let (size, sign) = if window.is_maximized() {
        ("Restore", parts::Sign::Restore)
    } else {
        ("Maximize", parts::Sign::Maximize)
    };
    use WindowControlArea::{Close, Max, Min};
    let minimize = |window: &mut Window| window.minimize_window();
    let maximize = |window: &mut Window| window.zoom_window();
    let close = |window: &mut Window| window.remove_window();
    Some(
        div()
            .flex()
            .h_full()
            .when(can.minimize, |s| {
                s.child(button("Minimize", parts::Sign::Minimize, Min, GROOVE, minimize))
            })
            .when(can.maximize, |s| s.child(button(size, sign, Max, GROOVE, maximize)))
            .child(button("Close", parts::Sign::Close, Close, 0xc42b1c, close)),
    )
}

/// The border, the round corners and the shadow where the system draws none.
pub fn around(content: Stateful<Div>, window: &mut Window) -> Stateful<Div> {
    let Decorations::Client { tiling } = window.window_decorations() else { return content };
    window.set_client_inset(BORDER);
    let free = |side: bool| if side { px(0.) } else { BORDER };
    let round = |a: bool, b: bool| if a || b { px(0.) } else { ROUND };
    let content = content
        .overflow_hidden()
        .border_color(rgb(EDGE))
        .when(!tiling.top, |s| s.border_t_1())
        .when(!tiling.bottom, |s| s.border_b_1())
        .when(!tiling.left, |s| s.border_l_1())
        .when(!tiling.right, |s| s.border_r_1())
        .rounded_tl(round(tiling.top, tiling.left))
        .rounded_tr(round(tiling.top, tiling.right))
        .rounded_bl(round(tiling.bottom, tiling.left))
        .rounded_br(round(tiling.bottom, tiling.right))
        .cursor(CursorStyle::Arrow)
        .when(!tiling.is_tiled(), |s| {
            let dark = gpui::black().opacity(0.5);
            s.shadow(vec![BoxShadow::new(px(0.), px(0.), dark).blur_radius(BORDER / 2.)])
        });
    let edges = canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        |bounds, hitbox, window, _| {
            use ResizeEdge::*;
            let Some(edge) = edge(window.mouse_position(), bounds.size) else { return };
            let cursor = match edge {
                Top | Bottom => CursorStyle::ResizeUpDown,
                Left | Right => CursorStyle::ResizeLeftRight,
                TopLeft | BottomRight => CursorStyle::ResizeUpLeftDownRight,
                TopRight | BottomLeft => CursorStyle::ResizeUpRightDownLeft,
            };
            window.set_cursor_style(cursor, &hitbox);
        },
    );
    div()
        .id("border")
        .size_full()
        .pt(free(tiling.top))
        .pb(free(tiling.bottom))
        .pl(free(tiling.left))
        .pr(free(tiling.right))
        .on_mouse_move(|_, window, _| window.refresh())
        .on_mouse_down(MouseButton::Left, |event, window, _| {
            if let Some(edge) = edge(event.position, window.viewport_size()) {
                window.start_window_resize(edge);
            }
        })
        .child(edges.absolute().size_full())
        .child(content)
}

/// The edge or corner of the window below the mouse.
fn edge(mouse: Point<Pixels>, size: Size<Pixels>) -> Option<ResizeEdge> {
    let (left, right) = (mouse.x < BORDER, mouse.x > size.width - BORDER);
    let (top, bottom) = (mouse.y < BORDER, mouse.y > size.height - BORDER);
    Some(match (left, right, top, bottom) {
        (true, _, true, _) => ResizeEdge::TopLeft,
        (_, true, true, _) => ResizeEdge::TopRight,
        (true, _, _, true) => ResizeEdge::BottomLeft,
        (_, true, _, true) => ResizeEdge::BottomRight,
        (true, ..) => ResizeEdge::Left,
        (_, true, ..) => ResizeEdge::Right,
        (_, _, true, _) => ResizeEdge::Top,
        (_, _, _, true) => ResizeEdge::Bottom,
        _ => return None,
    })
}
