#![warn(clippy::all, rust_2018_idioms)]

fn start_app() {
    use eframe::wasm_bindgen::JsCast as _;
    std::panic::set_hook(Box::new(console_error_panic_hook::hook));

    eframe::WebLogger::init(log::LevelFilter::Warn).ok();

    let web_options = eframe::WebOptions {
        wgpu_options: egui_wgpu::WgpuConfiguration {
            // Force WebGL backend for maximum compatibility
            wgpu_setup: egui_wgpu::WgpuSetup::CreateNew(egui_wgpu::WgpuSetupCreateNew {
                instance_descriptor: egui_wgpu::wgpu::InstanceDescriptor {
                    backends: egui_wgpu::wgpu::Backends::GL,
                    ..Default::default()
                },
                power_preference: egui_wgpu::wgpu::PowerPreference::HighPerformance,
                device_descriptor: std::sync::Arc::new(|_adapter| {
                    let mut limits = egui_wgpu::wgpu::Limits::downlevel_webgl2_defaults();
                    limits.max_texture_dimension_2d = 4096;
                    egui_wgpu::wgpu::DeviceDescriptor {
                        label: Some("egui_device"),
                        required_features: egui_wgpu::wgpu::Features::default(),
                        required_limits: limits,
                        memory_hints: egui_wgpu::wgpu::MemoryHints::default(),
                        trace: Default::default(),
                    }
                }),
                native_adapter_selector: None,
            }),
            ..Default::default()
        },
        ..Default::default()
    };

    wasm_bindgen_futures::spawn_local(async {
        let document = web_sys::window()
            .expect("No window")
            .document()
            .expect("No document");

        let canvas = document
            .get_element_by_id("the_canvas_id")
            .expect("Failed to find the_canvas_id")
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .expect("the_canvas_id was not a HtmlCanvasElement");

        let start_result = eframe::WebRunner::new()
            .start(
                canvas,
                web_options,
                Box::new(|cc| Ok(Box::new(rickify::RickifyApp::new(cc)))),
            )
            .await;

        if let Some(loading_text) = document.get_element_by_id("loading_text") {
            match start_result {
                Ok(_) => {
                    loading_text.remove();
                }
                Err(e) => {
                    use web_sys::js_sys::JsString;

                    loading_text.set_inner_html(&format!(
                        "<div> Please enable hardware acceleration in your browser :) </div> <div class=\"error\"> Error: {} </div>",
                        std::convert::Into::<JsString>::into(e.clone())
                    ));
                    panic!("Failed to start eframe: {e:?}");
                }
            }
        }
    });
}

pub fn main() {
    use wasm_bindgen::JsCast as _;
    console_error_panic_hook::set_once();

    // If we have a Window, we're on the page -> run the app.
    if web_sys::window().is_some() {
        start_app();
        return;
    }

    // Otherwise, if we have a DedicatedWorkerGlobalScope, we're in a worker -> install worker.
    if web_sys::js_sys::global()
        .dyn_ref::<web_sys::DedicatedWorkerGlobalScope>()
        .is_some()
    {
        rickify::worker_entry();
        return;
    }

    web_sys::console::warn_1(
        &"Unknown global (not Window / not DedicatedWorkerGlobalScope)".into(),
    );
}
