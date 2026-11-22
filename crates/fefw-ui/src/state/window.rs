//! Native desktop placement, minimum size and monitor-aware restoration.

use std::rc::Rc;
use std::time::Duration;

use nsh_core::desktop::{Display, TitleBarOptions, WindowAttributes, WindowMode, WindowPlacement};
use nsh_core::element::desktop::{current_window, displays};
use nsh_core::prelude::*;

use crate::state::{AppState, DraftsStore, WorkspaceStore};

/// Default client dimensions before the desktop backend reports monitor geometry.
pub const DEFAULT_WINDOW_SIZE: (i32, i32) = (1180, 740);
pub const MIN_WINDOW_WIDTH: f32 = 800.0;
pub const MIN_WINDOW_HEIGHT: f32 = 600.0;
const PLACEMENT_SAVE_DELAY: Duration = Duration::from_millis(300);

/// Fits remembered or initial bounds into the available desktop area.
pub fn fitted_placement(
    saved: Option<WindowPlacement>,
    displays: &[Display],
) -> Option<WindowPlacement> {
    let display = saved
        .and_then(|placement| {
            displays
                .iter()
                .find(|display| display.visible_bounds.intersects(&placement.bounds))
        })
        .or_else(|| displays.iter().find(|display| display.primary))
        .or_else(|| displays.first())?;
    let area = display.visible_bounds;
    if area.size.width.0 <= 0.0 || area.size.height.0 <= 0.0 {
        return None;
    }
    let initial = saved.is_none();
    let requested = saved
        .map(|placement| placement.bounds.size)
        .unwrap_or(Size::new(px(1180.0), px(740.0)));
    let fit = |value: f32, available: f32, minimum: f32| {
        let value = if value.is_finite() && value > 0.0 {
            value
        } else {
            minimum
        };
        let limit = if initial && available < value {
            available * 0.88
        } else {
            available
        };
        px(value.min(limit).max(minimum.min(available)).min(available))
    };
    let size = Size::new(
        fit(requested.width.0, area.size.width.0, MIN_WINDOW_WIDTH),
        fit(requested.height.0, area.size.height.0, MIN_WINDOW_HEIGHT),
    );
    let center = Point::new(
        area.origin.x + (area.size.width - size.width) / 2.0,
        area.origin.y + (area.size.height - size.height) / 2.0,
    );
    let origin = saved
        .map(|placement| placement.bounds.origin)
        .filter(|origin| origin.x.0.is_finite() && origin.y.0.is_finite())
        .unwrap_or(center);
    let origin = Point::new(
        px(origin.x.0.clamp(
            area.origin.x.0,
            area.origin.x.0 + area.size.width.0 - size.width.0,
        )),
        px(origin.y.0.clamp(
            area.origin.y.0,
            area.origin.y.0 + area.size.height.0 - size.height.0,
        )),
    );
    Some(WindowPlacement::new(
        saved.map_or(WindowMode::Normal, |placement| placement.mode),
        Bounds::new(origin, size),
    ))
}

/// Installs native frame behavior and saves placements only after restoration is observed.
pub fn install(workspace: WorkspaceStore, drafts: DraftsStore) -> Rc<dyn Fn()> {
    let window = current_window();
    let mut attributes = WindowAttributes::default();
    attributes.title = Some("FEFW Save Editor".to_owned());
    attributes.title_bar = Some(TitleBarOptions::default());
    attributes.close_on_press = Some(false);
    attributes.min_size = Some(Some(Size::new(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT))));
    window.set(attributes);
    let saved = workspace.state.with(|app| app.config.window_placement);
    let ready = signal(false);
    let requested = signal(None::<WindowPlacement>);
    let pending = stored(None::<WindowPlacement>);
    let scheduled = stored(None::<Spawned<()>>);
    let owner = Owner::current();
    let placement_window = window.clone();
    effect(move || {
        let Some(current) = placement_window.state() else {
            return;
        };
        let screens = displays();
        if !ready.get_untracked() {
            let Some(placement) = fitted_placement(saved, &screens) else {
                return;
            };
            placement_window.set_placement(placement);
            requested.set(Some(current.placement));
            ready.set(true);
            return;
        }
        if requested
            .get_untracked()
            .is_some_and(|placement| placement == current.placement)
        {
            return;
        }
        requested.set(None);
        let placement = current.placement;
        if pending.with(|pending| *pending == Some(placement)) {
            return;
        }
        if let Some(previous) = scheduled.replace(None) {
            previous.cancel();
        }
        if workspace
            .state
            .with(|app| app.config.window_placement == Some(placement))
        {
            pending.replace(None);
            return;
        }
        pending.replace(Some(placement));
        scheduled.replace(Some(owner.run(move || {
            set_timeout(PLACEMENT_SAVE_DELAY, move || {
                persist_pending_placement(workspace.state, pending)
            })
        })));
    });
    let closing_window = window.clone();
    let request_close: Rc<dyn Fn()> = Rc::new(move || {
        if let Some(previous) = scheduled.replace(None) {
            previous.cancel();
        }
        persist_pending_placement(workspace.state, pending);
        if drafts.dirty.get_untracked() {
            workspace.quit_open.set(true);
        } else {
            closing_window.close();
        }
    });
    let native_close = Rc::clone(&request_close);
    window.on_close_press(move |_| native_close());
    request_close
}

fn persist_pending_placement(state: Stored<AppState>, pending: Stored<Option<WindowPlacement>>) {
    if let Some(placement) = pending.replace(None) {
        state.with(|app| {
            if app.config.window_placement != Some(placement) {
                app.config.window_placement = Some(placement);
                let _ = app.save_config();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::desktop::DisplayId;

    fn display(width: f32, height: f32) -> Display {
        let bounds = Bounds::new(
            Point::new(px(0.0), px(24.0)),
            Size::new(px(width), px(height)),
        );
        Display::new(DisplayId(1), bounds, bounds, true)
    }

    #[test]
    fn initial_window_fits_a_scaled_laptop_work_area() {
        let area = display(1024.0, 640.0);
        let placement =
            fitted_placement(None, std::slice::from_ref(&area)).expect("desktop placement");
        assert!(placement.bounds.size.width.0 >= MIN_WINDOW_WIDTH);
        assert!(placement.bounds.size.height.0 >= MIN_WINDOW_HEIGHT);
        assert!(placement.bounds.origin.y.0 + placement.bounds.size.height.0 <= 664.0);
    }

    #[test]
    fn unplugged_display_and_invalid_sizes_are_recovered() {
        let saved = WindowPlacement::new(
            WindowMode::Normal,
            Bounds::new(
                Point::new(px(4000.0), px(-900.0)),
                Size::new(px(2200.0), px(1500.0)),
            ),
        );
        let placement =
            fitted_placement(Some(saved), &[display(1440.0, 800.0)]).expect("desktop placement");
        assert!(placement.bounds.origin.x.0 >= 0.0);
        assert!(placement.bounds.origin.y.0 >= 24.0);
        assert!(placement.bounds.size.width.0 <= 1440.0);
        assert!(placement.bounds.size.height.0 <= 800.0);
        assert!(fitted_placement(None, &[]).is_none());
    }
}
