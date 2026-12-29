use super::{Appearance, Backend};
use crate::ui::theme::WINDOW_RADIUS;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use rustix::fs::{MemfdFlags, memfd_create};
use std::{fs::File, io::Write, os::fd::AsFd};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
    backend::{Backend as Library, ObjectId},
    delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer::WlBuffer,
        wl_compositor::WlCompositor,
        wl_region::WlRegion,
        wl_registry::{self, WlRegistry},
        wl_shm::{Format, WlShm},
        wl_shm_pool::WlShmPool,
        wl_subcompositor::WlSubcompositor,
        wl_subsurface::WlSubsurface,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter};

const MARGIN: i32 = 40;
const INSET: i32 = 28;
const CORNER: i32 = MARGIN + INSET;
const STRETCH: i32 = 4;
const OVERLAP: i32 = 2;
const SIDE: i32 = 2 * CORNER + STRETCH;
const LAYERS: [Layer; 2] = [
    Layer {
        drop: 1.0,
        spread: 5.0,
        strength: 0.20,
    },
    Layer {
        drop: 6.0,
        spread: 15.0,
        strength: 0.30,
    },
];
const UNFOCUSED: f32 = 0.55;

struct Layer {
    drop: f32,
    spread: f32,
    strength: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Piece {
    source: [i32; 4],
    target: [i32; 4],
}

fn pieces(width: i32, height: i32) -> [Piece; 8] {
    let far = CORNER + STRETCH;
    let edge = MARGIN + OVERLAP;
    let (right, bottom) = (width - INSET, height - INSET);
    let (across, down) = (width - 2 * INSET, height - 2 * INSET);
    let piece = |source, target| Piece { source, target };
    [
        piece([0, 0, CORNER, CORNER], [-MARGIN, -MARGIN, CORNER, CORNER]),
        piece([far, 0, CORNER, CORNER], [right, -MARGIN, CORNER, CORNER]),
        piece([0, far, CORNER, CORNER], [-MARGIN, bottom, CORNER, CORNER]),
        piece([far, far, CORNER, CORNER], [right, bottom, CORNER, CORNER]),
        piece([CORNER, 0, STRETCH, edge], [INSET, -MARGIN, across, edge]),
        piece(
            [CORNER, SIDE - edge, STRETCH, edge],
            [INSET, height - OVERLAP, across, edge],
        ),
        piece([0, CORNER, edge, STRETCH], [-MARGIN, INSET, edge, down]),
        piece(
            [SIDE - edge, CORNER, edge, STRETCH],
            [width - OVERLAP, INSET, edge, down],
        ),
    ]
}

fn opacity(x: i32, y: i32) -> f32 {
    let center = SIDE as f32 / 2.0;
    let radius = f32::from(WINDOW_RADIUS);
    let straight = center - MARGIN as f32 - radius;
    let clear = LAYERS.iter().fold(1.0, |clear, layer| {
        let across = ((x as f32 + 0.5 - center).abs() - straight).max(0.0);
        let down = ((y as f32 + 0.5 - center - layer.drop).abs() - straight).max(0.0);
        let distance = (across.hypot(down) - radius).max(0.0) / layer.spread;
        clear * (1.0 - layer.strength * (-distance * distance).exp())
    });
    1.0 - clear
}

fn pixels() -> Vec<u8> {
    let mut bytes = Vec::with_capacity((SIDE * SIDE * 4 * 2) as usize);
    for fade in [UNFOCUSED, 1.0] {
        for y in 0..SIDE {
            for x in 0..SIDE {
                let alpha = (opacity(x, y) * fade * 255.0).round() as u32;
                bytes.extend((alpha << 24).to_ne_bytes());
            }
        }
    }
    bytes
}

struct State;

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(State: WlCompositor);
delegate_noop!(State: WlSubcompositor);
delegate_noop!(State: WlSubsurface);
delegate_noop!(State: WlRegion);
delegate_noop!(State: WlShmPool);
delegate_noop!(State: WpViewporter);
delegate_noop!(State: WpViewport);
delegate_noop!(State: ignore WlShm);
delegate_noop!(State: ignore WlBuffer);
delegate_noop!(State: ignore WlSurface);

struct Part {
    surface: WlSurface,
    subsurface: WlSubsurface,
    viewport: WpViewport,
}

pub struct Surfaces {
    queue: EventQueue<State>,
    connection: Connection,
    parts: Vec<Part>,
    buffers: [WlBuffer; 2],
}

impl Surfaces {
    pub fn connect(creation: &eframe::CreationContext<'_>) -> Option<Self> {
        let RawDisplayHandle::Wayland(display) = creation.display_handle().ok()?.as_raw() else {
            return None;
        };
        let RawWindowHandle::Wayland(window) = creation.window_handle().ok()?.as_raw() else {
            return None;
        };
        // SAFETY: the display outlives the application, which drops these surfaces when it exits.
        let library = unsafe { Library::from_foreign_display(display.display.as_ptr().cast()) };
        let connection = Connection::from_backend(library);
        // SAFETY: the pointer is the live `wl_surface` of the window that is being created.
        let id = unsafe { ObjectId::from_ptr(WlSurface::interface(), window.surface.as_ptr().cast()) }.ok()?;
        let parent = WlSurface::from_id(&connection, id).ok()?;

        let (globals, queue) = registry_queue_init::<State>(&connection).ok()?;
        let handle = queue.handle();
        let compositor: WlCompositor = globals.bind(&handle, 1..=4, ()).ok()?;
        let subcompositor: WlSubcompositor = globals.bind(&handle, 1..=1, ()).ok()?;
        let memory: WlShm = globals.bind(&handle, 1..=1, ()).ok()?;
        let viewporter: WpViewporter = globals.bind(&handle, 1..=1, ()).ok()?;

        let bytes = pixels();
        let mut file = File::from(memfd_create("bytepad-shadow", MemfdFlags::CLOEXEC).ok()?);
        file.write_all(&bytes).ok()?;
        let pool = memory.create_pool(file.as_fd(), bytes.len() as i32, &handle, ());
        let buffers = [0, 1].map(|index| {
            let offset = index * SIDE * SIDE * 4;
            pool.create_buffer(offset, SIDE, SIDE, SIDE * 4, Format::Argb8888, &handle, ())
        });
        pool.destroy();

        let nothing = compositor.create_region(&handle, ());
        let parts = (0..8)
            .map(|_| {
                let surface = compositor.create_surface(&handle, ());
                surface.set_input_region(Some(&nothing));
                let subsurface = subcompositor.get_subsurface(&surface, &parent, &handle, ());
                subsurface.place_below(&parent);
                let viewport = viewporter.get_viewport(&surface, &handle, ());
                Part {
                    surface,
                    subsurface,
                    viewport,
                }
            })
            .collect();
        nothing.destroy();
        Some(Self {
            queue,
            connection,
            parts,
            buffers,
        })
    }

    fn finish(&mut self) {
        let _ = self.queue.dispatch_pending(&mut State);
        let _ = self.connection.flush();
    }
}

impl Backend for Surfaces {
    fn show(&mut self, appearance: Appearance) {
        let (width, height) = (appearance.size.x.round() as i32, appearance.size.y.round() as i32);
        if width <= 2 * INSET || height <= 2 * INSET {
            return self.hide();
        }
        for (part, piece) in self.parts.iter().zip(pieces(width, height)) {
            let [x, y, w, h] = piece.source.map(f64::from);
            part.viewport.set_source(x, y, w, h);
            let [x, y, w, h] = piece.target;
            part.viewport.set_destination(w, h);
            part.subsurface.set_position(x, y);
            part.surface
                .attach(Some(&self.buffers[usize::from(appearance.focused)]), 0, 0);
            part.surface.damage(0, 0, w, h);
            part.surface.commit();
        }
        self.finish();
    }

    fn hide(&mut self) {
        for part in &self.parts {
            part.surface.attach(None, 0, 0);
            part.surface.commit();
        }
        self.finish();
    }
}

impl Drop for Surfaces {
    fn drop(&mut self) {
        for part in &self.parts {
            part.viewport.destroy();
            part.subsurface.destroy();
            part.surface.destroy();
        }
        self.buffers.iter().for_each(WlBuffer::destroy);
        self.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shadow_fades_out_and_surrounds_the_window() {
        let border = (0..SIDE).flat_map(|i| [(i, 0), (i, SIDE - 1), (0, i), (SIDE - 1, i)]);
        assert!(border.into_iter().all(|(x, y)| opacity(x, y) * 255.0 < 1.0));
        let middle = SIDE / 2;
        assert!(opacity(middle, SIDE - MARGIN) > opacity(middle, MARGIN - 1));
        assert!((0..STRETCH).all(|i| opacity(CORNER + i, 20) == opacity(CORNER, 20)));
        assert!((0..STRETCH).all(|i| opacity(20, CORNER + i) == opacity(20, CORNER)));
    }

    #[test]
    fn pieces_join_without_gaps() {
        let (width, height) = (900, 600);
        let covered = |x: i32, y: i32| {
            let hits = pieces(width, height).into_iter().filter(|p| {
                let [left, top, w, h] = p.target;
                (left..left + w).contains(&x) && (top..top + h).contains(&y)
            });
            hits.count()
        };
        for x in -MARGIN..width + MARGIN {
            assert_eq!((covered(x, -1), covered(x, height)), (1, 1), "{x}");
        }
        for y in -MARGIN..height + MARGIN {
            assert_eq!((covered(-1, y), covered(width, y)), (1, 1), "{y}");
        }
    }
}
