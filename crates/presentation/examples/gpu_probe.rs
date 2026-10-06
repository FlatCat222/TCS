//! Probes each graphics backend separately and prints what works. A
//! diagnostic for "it doesn't start on my machine" reports. If the process
//! dies at a step, that driver crashes (for example, Intel UHD 630 Vulkan
//! driver 27.20.100.9664 dies creating a device; see DECISIONS.md D-046).
//!
//! ```sh
//! cargo run -p engine-presentation --example gpu_probe
//! cargo run -p engine-presentation --example gpu_probe -- gl    # one backend only
//! ```

use std::io::Write;

fn main() {
    let only = std::env::args().nth(1);
    let backends = [
        ("vulkan", wgpu::Backends::VULKAN),
        ("dx12", wgpu::Backends::DX12),
        ("metal", wgpu::Backends::METAL),
        ("gl", wgpu::Backends::GL),
    ];
    for (name, backends) in backends {
        if only.as_deref().is_some_and(|o| o != name) {
            continue;
        }
        let step = |msg: &str| {
            print!("{name}: {msg} ... ");
            std::io::stdout().flush().ok();
        };
        step("instance");
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        println!("ok");
        for force_fallback_adapter in [false, true] {
            step(if force_fallback_adapter {
                "fallback adapter"
            } else {
                "adapter"
            });
            let adapter =
                pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    force_fallback_adapter,
                    ..Default::default()
                }));
            match adapter {
                Ok(a) => {
                    let info = a.get_info();
                    println!(
                        "{} ({:?}, driver {})",
                        info.name, info.device_type, info.driver_info
                    );
                    step("device");
                    let limits =
                        wgpu::Limits::downlevel_webgl2_defaults().using_resolution(a.limits());
                    match pollster::block_on(a.request_device(&wgpu::DeviceDescriptor {
                        required_limits: limits,
                        ..Default::default()
                    })) {
                        Ok(_) => println!("ok"),
                        Err(e) => println!("FAILED: {e}"),
                    }
                }
                Err(e) => println!("none ({e})"),
            }
        }
    }
}
