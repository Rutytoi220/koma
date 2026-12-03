pub use aperture_engine as engine;

#[cfg(target_os = "linux")]
mod wayland_subsurface;

use std::path::Path;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};

use engine::{
    AdjustmentGroup, Adjustments, ApertureEngine, DocumentState, ExportOptions, HistogramData,
    HistoryState, ImageMetadata, ViewTransform, ViewportBounds,
};
use raw_window_handle::{
    HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle, WaylandWindowHandle,
};
use serde::Serialize;
use tauri::{Manager, State, WindowEvent};

struct InnerState {
    engine: ApertureEngine,
    document: DocumentState,
    viewport: ViewportBounds,
    transform: ViewTransform,
    #[cfg(target_os = "linux")]
    _wayland_subsurface: Option<wayland_subsurface::WaylandSubsurface>,
}

impl InnerState {
    fn render(&mut self) {
        if let Err(e) = self.engine.render_to_surface(
            &self.document.adjustments,
            &self.viewport,
            &self.transform,
        ) {
            log::warn!("Surface render error: {e}");
        }
    }
}

struct AppState(Arc<Mutex<InnerState>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenImageResponse {
    metadata: ImageMetadata,
    history: HistoryState,
    histogram: HistogramData,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StateUpdateResponse {
    history: HistoryState,
    histogram: HistogramData,
}

#[tauri::command]
fn open_image(path: String, state: State<AppState>) -> Result<OpenImageResponse, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let metadata = guard
        .engine
        .load_image(Path::new(&path))
        .map_err(|e| e.to_string())?;
    guard.document.set_image(metadata.clone());
    guard.transform = ViewTransform::default();
    let adj = guard.document.adjustments;
    let histogram = guard
        .engine
        .compute_histogram(&adj)
        .map_err(|e| e.to_string())?;
    guard.render();
    let history = guard.document.history_state();
    Ok(OpenImageResponse {
        metadata,
        history,
        histogram,
    })
}

#[tauri::command]
fn preview_adjustments(
    adjustments: Adjustments,
    state: State<AppState>,
) -> Result<HistogramData, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    guard.document.preview_adjustments(adjustments);
    guard.render();
    guard
        .engine
        .compute_histogram(&adjustments)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn commit_adjustments(
    before: Adjustments,
    after: Adjustments,
    state: State<AppState>,
) -> Result<StateUpdateResponse, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let history = guard.document.commit_adjustments(before, after);
    guard.render();
    let histogram = guard
        .engine
        .compute_histogram(&history.adjustments)
        .map_err(|e| e.to_string())?;
    Ok(StateUpdateResponse { history, histogram })
}

#[tauri::command]
fn undo(state: State<AppState>) -> Result<StateUpdateResponse, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let history = guard.document.undo();
    guard.render();
    let histogram = guard
        .engine
        .compute_histogram(&history.adjustments)
        .map_err(|e| e.to_string())?;
    Ok(StateUpdateResponse { history, histogram })
}

#[tauri::command]
fn redo(state: State<AppState>) -> Result<StateUpdateResponse, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let history = guard.document.redo();
    guard.render();
    let histogram = guard
        .engine
        .compute_histogram(&history.adjustments)
        .map_err(|e| e.to_string())?;
    Ok(StateUpdateResponse { history, histogram })
}

#[tauri::command]
fn reset_group(group: AdjustmentGroup, state: State<AppState>) -> Result<StateUpdateResponse, String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let history = guard.document.reset_group(group);
    guard.render();
    let histogram = guard
        .engine
        .compute_histogram(&history.adjustments)
        .map_err(|e| e.to_string())?;
    Ok(StateUpdateResponse { history, histogram })
}

#[tauri::command]
fn set_viewport_bounds(bounds: ViewportBounds, state: State<AppState>) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    guard.viewport = bounds;
    #[cfg(target_os = "linux")]
    if let Some(sub) = &guard._wayland_subsurface {
        let scale = bounds.scale_factor.max(0.5);
        sub.set_position(
            (bounds.x / scale).round() as i32,
            (bounds.y / scale).round() as i32,
        );
        guard.engine.resize_surface(
            (bounds.width.round() as u32).max(1),
            (bounds.height.round() as u32).max(1),
        );
        guard.render();
        return Ok(());
    }
    guard
        .engine
        .resize_surface(bounds.window_width, bounds.window_height);
    guard.render();
    Ok(())
}

#[tauri::command]
fn set_view_transform(transform: ViewTransform, state: State<AppState>) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    guard.transform = transform;
    guard.render();
    Ok(())
}

#[tauri::command]
fn export_image(options: ExportOptions, state: State<AppState>) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    let adj = guard.document.adjustments;
    guard
        .engine
        .export_full_res(&adj, &options)
        .map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    env_logger::init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let window = app
                .get_webview_window("main")
                .expect("Main webview window not found");

            let size = window.inner_size().unwrap_or(tauri::PhysicalSize {
                width: 1440,
                height: 900,
            });
            let scale = window.scale_factor().unwrap_or(1.0) as f32;

            #[cfg(target_os = "linux")]
            let (engine, wayland_sub) = {
                let disp = window.display_handle().ok().map(|d| d.as_raw());
                let win = window.window_handle().ok().map(|w| w.as_raw());
                match (disp, win) {
                    (Some(RawDisplayHandle::Wayland(dh)), Some(RawWindowHandle::Wayland(wh))) => {
                        match unsafe {
                            wayland_subsurface::WaylandSubsurface::create(
                                dh.display.as_ptr(),
                                wh.surface.as_ptr(),
                            )
                        } {
                            Ok(sub) => {
                                let child_nn = NonNull::new(sub.surface_ptr())
                                    .expect("Wayland subsurface pointer is null");
                                let raw_target = wgpu::SurfaceTargetUnsafe::RawHandle {
                                    raw_display_handle: RawDisplayHandle::Wayland(dh),
                                    raw_window_handle: RawWindowHandle::Wayland(
                                        WaylandWindowHandle::new(child_nn),
                                    ),
                                };
                                let eng = match unsafe {
                                    ApertureEngine::new_with_raw_surface(
                                        raw_target,
                                        (size.width as f32 - 320.0 * scale).max(1.0) as u32,
                                        (size.height as f32 - 48.0 * scale).max(1.0) as u32,
                                        true,
                                    )
                                } {
                                    Ok(e) => e,
                                    Err(err) => {
                                        log::error!("Failed to create wgpu subsurface ({err}); falling back to headless");
                                        ApertureEngine::new_headless()?
                                    }
                                };
                                sub.set_position(0, 48);
                                (eng, Some(sub))
                            }
                            Err(err) => {
                                log::error!("Wayland subsurface creation failed ({err}); falling back to headless");
                                (ApertureEngine::new_headless()?, None)
                            }
                        }
                    }
                    _ => {
                        let eng = match ApertureEngine::new_with_surface(
                            wgpu::SurfaceTarget::from(window.clone()),
                            size.width,
                            size.height,
                        ) {
                            Ok(e) => e,
                            Err(err) => {
                                log::error!("Failed to create wgpu surface ({err}); falling back to headless");
                                ApertureEngine::new_headless()?
                            }
                        };
                        (eng, None)
                    }
                }
            };

            #[cfg(not(target_os = "linux"))]
            let engine = match ApertureEngine::new_with_surface(
                wgpu::SurfaceTarget::from(window.clone()),
                size.width,
                size.height,
            ) {
                Ok(e) => e,
                Err(err) => {
                    log::error!("Failed to create wgpu surface ({err}); falling back to headless");
                    ApertureEngine::new_headless()?
                }
            };

            let shared = Arc::new(Mutex::new(InnerState {
                engine,
                document: DocumentState::new(),
                viewport: ViewportBounds {
                    x: 0.0,
                    y: 48.0 * scale,
                    width: (size.width as f32 - 320.0 * scale).max(1.0),
                    height: (size.height as f32 - 48.0 * scale).max(1.0),
                    window_width: size.width,
                    window_height: size.height,
                    scale_factor: scale,
                },
                transform: ViewTransform::default(),
                #[cfg(target_os = "linux")]
                _wayland_subsurface: wayland_sub,
            }));

            let win_shared = Arc::clone(&shared);
            window.on_window_event(move |event| {
                if let WindowEvent::Resized(new_size) = event {
                    if let Ok(mut guard) = win_shared.lock() {
                        guard.viewport.window_width = new_size.width;
                        guard.viewport.window_height = new_size.height;
                        #[cfg(target_os = "linux")]
                        let is_wayland_sub = guard._wayland_subsurface.is_some();
                        #[cfg(not(target_os = "linux"))]
                        let is_wayland_sub = false;
                        if !is_wayland_sub {
                            guard
                                .engine
                                .resize_surface(new_size.width, new_size.height);
                            guard.render();
                        }
                    }
                }
            });

            app.manage(AppState(shared));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            open_image,
            preview_adjustments,
            commit_adjustments,
            undo,
            redo,
            reset_group,
            set_viewport_bounds,
            set_view_transform,
            export_image,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Aperture");
}
