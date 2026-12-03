use std::ffi::c_void;

use wayland_backend::client::{Backend, ObjectId};
use wayland_client::protocol::{
    wl_compositor::WlCompositor, wl_region::WlRegion, wl_registry,
    wl_subcompositor::WlSubcompositor, wl_subsurface::WlSubsurface, wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};

#[derive(Default)]
struct RegistryState {
    compositor: Option<WlCompositor>,
    subcompositor: Option<WlSubcompositor>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for RegistryState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "wl_compositor" => {
                    state.compositor =
                        Some(registry.bind::<WlCompositor, _, _>(name, version.min(6), qh, ()));
                }
                "wl_subcompositor" => {
                    state.subcompositor = Some(registry.bind::<WlSubcompositor, _, _>(
                        name,
                        version.min(1),
                        qh,
                        (),
                    ));
                }
                _ => {}
            }
        }
    }
}

macro_rules! noop_dispatch {
    ($($ty:ty),* $(,)?) => {
        $(
            impl Dispatch<$ty, ()> for RegistryState {
                fn event(
                    _: &mut Self,
                    _: &$ty,
                    _: <$ty as Proxy>::Event,
                    _: &(),
                    _: &Connection,
                    _: &QueueHandle<Self>,
                ) {}
            }
        )*
    };
}

noop_dispatch!(WlCompositor, WlSubcompositor, WlSurface, WlSubsurface, WlRegion);

pub struct WaylandSubsurface {
    conn: Connection,
    parent_surface: WlSurface,
    _child_surface: WlSurface,
    subsurface: WlSubsurface,
    child_ptr: *mut c_void,
}

unsafe impl Send for WaylandSubsurface {}
unsafe impl Sync for WaylandSubsurface {}

impl WaylandSubsurface {
    /// Create a desynced `wl_subsurface` placed below `parent_surface_ptr` with an empty
    /// input region so all pointer/scroll events pass through to the webview.
    pub unsafe fn create(
        wl_display_ptr: *mut c_void,
        parent_surface_ptr: *mut c_void,
    ) -> Result<Self, String> {
        let backend = unsafe { Backend::from_foreign_display(wl_display_ptr as *mut _) };
        let conn = Connection::from_backend(backend);

        let mut queue = conn.new_event_queue::<RegistryState>();
        let qh = queue.handle();
        let mut state = RegistryState::default();

        let display = conn.display();
        let _registry = display.get_registry(&qh, ());
        queue
            .roundtrip(&mut state)
            .map_err(|e| format!("Wayland registry roundtrip failed: {e}"))?;

        let compositor = state
            .compositor
            .as_ref()
            .ok_or("Missing wl_compositor global")?;
        let subcompositor = state
            .subcompositor
            .as_ref()
            .ok_or("Missing wl_subcompositor global")?;

        let parent_id = unsafe {
            ObjectId::from_ptr(WlSurface::interface(), parent_surface_ptr as *mut _)
        }
        .map_err(|e| format!("Invalid parent wl_surface pointer: {e}"))?;
        let parent_surface = WlSurface::from_id(&conn, parent_id)
            .map_err(|e| format!("Failed to wrap parent wl_surface: {e}"))?;

        let child_surface = compositor.create_surface(&qh, ());
        let empty_region = compositor.create_region(&qh, ());
        child_surface.set_input_region(Some(&empty_region));
        empty_region.destroy();

        let subsurface = subcompositor.get_subsurface(&child_surface, &parent_surface, &qh, ());
        subsurface.set_desync();
        subsurface.place_above(&parent_surface);
        child_surface.commit();
        parent_surface.commit();

        queue
            .roundtrip(&mut state)
            .map_err(|e| format!("Wayland subsurface roundtrip failed: {e}"))?;

        let child_ptr = child_surface.id().as_ptr() as *mut c_void;
        Ok(Self {
            conn,
            parent_surface,
            _child_surface: child_surface,
            subsurface,
            child_ptr,
        })
    }

    pub fn set_position(&self, logical_x: i32, logical_y: i32) {
        self.subsurface.set_position(logical_x, logical_y);
        self.subsurface.place_above(&self.parent_surface);
        self.parent_surface.commit();
        let _ = self.conn.flush();
    }

    pub fn surface_ptr(&self) -> *mut c_void {
        self.child_ptr
    }
}
