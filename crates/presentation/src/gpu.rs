//! GPU setup with a backend fallback chain and a driver crash guard (D-042,
//! D-046).
//!
//! # Crash guard
//! Some drivers crash the whole process while a device is being created (no
//! error is returned, so nothing can be caught). Before each attempt the
//! engine writes a marker file naming the backend, adapter, and driver; after
//! the attempt it removes it. If the game starts and finds a marker, the
//! previous run died during that attempt: the entry is added to a blocklist
//! and skipped from then on. Entries include the driver version, so a driver
//! update gets a fresh try. Delete `gpu_blocklist.txt` to retry everything.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Which graphics API to try first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackendPreference {
    /// The platform's usual order: Windows DX12, Vulkan, GL; macOS Metal,
    /// GL; others Vulkan, GL.
    Auto,
    Vulkan,
    Dx12,
    Metal,
    /// OpenGL / OpenGL ES 3.0. The low-end path the retro look must run on.
    Gl,
}

/// GPU settings. Loaded from `config/app.ron` (`render.gpu`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GpuSettings {
    pub backend: BackendPreference,
    /// Wait for the display's refresh (no tearing).
    pub vsync: bool,
    /// Prefer the integrated GPU (less power) over a discrete one.
    pub low_power: bool,
}

impl Default for GpuSettings {
    fn default() -> Self {
        Self {
            backend: BackendPreference::Auto,
            vsync: true,
            low_power: false,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum GpuError {
    #[error("no usable GPU found (tried: {0})")]
    NoUsableGpu(String),
}

/// The device everything renders with. Cheap to clone (wgpu handles are
/// reference counted).
#[derive(Debug, Clone)]
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: wgpu::AdapterInfo,
}

impl Gpu {
    /// Creates a GPU and a surface for `window`, walking the fallback chain
    /// until something works. `guard_dir` is where crash-guard files live
    /// (the per-user data folder); `None` disables the guard.
    pub fn with_surface<W>(
        window: W,
        settings: &GpuSettings,
        guard_dir: Option<&Path>,
    ) -> Result<(Self, wgpu::Surface<'static>), GpuError>
    where
        W: Into<wgpu::SurfaceTarget<'static>> + Clone,
    {
        let guard = guard_dir.map(CrashGuard::new);
        if let Some(g) = &guard {
            g.recover_from_previous_crash();
        }
        let mut tried = Vec::new();
        for (name, backends) in candidates(settings.backend) {
            if guard.as_ref().is_some_and(|g| g.is_blocked(name)) {
                tracing::warn!(backend = name, "skipping: blocklisted after a driver crash");
                continue;
            }
            let instance = new_instance(backends);
            let surface = match instance.create_surface(window.clone()) {
                Ok(s) => s,
                Err(e) => {
                    tracing::warn!(backend = name, "surface creation failed: {e}");
                    tried.push(format!("{name}: surface: {e}"));
                    continue;
                }
            };
            match open(
                &instance,
                name,
                settings.low_power,
                false,
                Some(&surface),
                guard.as_ref(),
            ) {
                Ok(gpu) => return Ok((gpu, surface)),
                Err(e) => {
                    tracing::warn!(backend = name, "unusable: {e}");
                    tried.push(format!("{name}: {e}"));
                }
            }
        }
        Err(GpuError::NoUsableGpu(tried.join("; ")))
    }

    /// Creates a GPU with no window, for tests and offscreen rendering. Tries
    /// real adapters first, then software fallback adapters (WARP,
    /// lavapipe, llvmpipe). `None` if nothing is available. No crash guard.
    ///
    /// Set `ENGINE_GPU_BACKEND` to `vulkan`, `dx12`, `metal`, or `gl` to try that
    /// backend first (for example, to run GPU tests on the OpenGL path).
    pub fn headless() -> Option<Self> {
        let preference = match std::env::var("ENGINE_GPU_BACKEND").as_deref() {
            Ok("vulkan") => BackendPreference::Vulkan,
            Ok("dx12") => BackendPreference::Dx12,
            Ok("metal") => BackendPreference::Metal,
            Ok("gl") => BackendPreference::Gl,
            _ => BackendPreference::Auto,
        };
        for force_fallback in [false, true] {
            for (name, backends) in candidates(preference) {
                let instance = new_instance(backends);
                if let Ok(gpu) = open(&instance, name, false, force_fallback, None, None) {
                    return Some(gpu);
                }
            }
        }
        None
    }

    /// A one-line description for logs and the inspector.
    pub fn describe(&self) -> String {
        format!(
            "{} ({:?}, {:?}, driver {})",
            self.info.name, self.info.backend, self.info.device_type, self.info.driver_info
        )
    }
}

/// Backends to try, in order, one at a time (so a crash can be attributed).
fn candidates(preference: BackendPreference) -> Vec<(&'static str, wgpu::Backends)> {
    let auto: &[(&str, wgpu::Backends)] = if cfg!(target_os = "windows") {
        // Prefer DX12: some older Intel Vulkan drivers crash at device
        // creation (D-046).
        &[
            ("dx12", wgpu::Backends::DX12),
            ("vulkan", wgpu::Backends::VULKAN),
            ("gl", wgpu::Backends::GL),
        ]
    } else if cfg!(target_os = "macos") {
        &[("metal", wgpu::Backends::METAL), ("gl", wgpu::Backends::GL)]
    } else {
        &[
            ("vulkan", wgpu::Backends::VULKAN),
            ("gl", wgpu::Backends::GL),
        ]
    };
    let first = match preference {
        BackendPreference::Auto => None,
        BackendPreference::Vulkan => Some(("vulkan", wgpu::Backends::VULKAN)),
        BackendPreference::Dx12 => Some(("dx12", wgpu::Backends::DX12)),
        BackendPreference::Metal => Some(("metal", wgpu::Backends::METAL)),
        BackendPreference::Gl => Some(("gl", wgpu::Backends::GL)),
    };
    // Whatever was asked for, continue through the rest of the chain rather
    // than refuse to run.
    let mut list: Vec<_> = first.into_iter().collect();
    for &entry in auto {
        if !list.contains(&entry) {
            list.push(entry);
        }
    }
    list
}

fn new_instance(backends: wgpu::Backends) -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
}

fn open(
    instance: &wgpu::Instance,
    backend_name: &str,
    low_power: bool,
    force_fallback_adapter: bool,
    surface: Option<&wgpu::Surface<'_>>,
    guard: Option<&CrashGuard>,
) -> Result<Gpu, String> {
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: if low_power {
            wgpu::PowerPreference::LowPower
        } else {
            wgpu::PowerPreference::HighPerformance
        },
        force_fallback_adapter,
        compatible_surface: surface,
        apply_limit_buckets: false,
    }))
    .map_err(|e| format!("no adapter: {e}"))?;
    let info = adapter.get_info();
    let key = format!("{backend_name}|{}|{}", info.name, info.driver_info);
    if guard.is_some_and(|g| g.is_blocked(&key)) {
        return Err("blocklisted after a driver crash".into());
    }

    // The retro path must stay inside WebGL2-class downlevel limits (no
    // compute, no storage buffers) so it runs on OpenGL ES 3.0 (CLAUDE.md
    // rule 9). Requesting exactly those limits makes wgpu enforce it.
    let limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
    if let Some(g) = guard {
        g.begin_attempt(&key);
    }
    let result = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("engine device"),
        // Smaller GPU memory blocks: on integrated GPUs, video memory is
        // system RAM, and the default favors speed with very large blocks
        // (D-049).
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        required_limits: limits,
        ..Default::default()
    }));
    if let Some(g) = guard {
        g.end_attempt();
    }
    let (device, queue) = result.map_err(|e| format!("device: {e}"))?;
    Ok(Gpu {
        instance: instance.clone(),
        adapter,
        device,
        queue,
        info,
    })
}

/// Marker and blocklist files for surviving driver crashes (module docs).
struct CrashGuard {
    attempt: PathBuf,
    blocklist: PathBuf,
}

impl CrashGuard {
    fn new(dir: &Path) -> Self {
        let _ = std::fs::create_dir_all(dir);
        Self {
            attempt: dir.join("gpu_attempt.txt"),
            blocklist: dir.join("gpu_blocklist.txt"),
        }
    }

    /// If the last run died mid-attempt, blocklist what it was trying.
    fn recover_from_previous_crash(&self) {
        let Ok(key) = std::fs::read_to_string(&self.attempt) else {
            return;
        };
        let key = key.trim();
        tracing::warn!(
            attempt = key,
            blocklist = %self.blocklist.display(),
            "the previous run crashed while creating a GPU device; blocklisting it"
        );
        let mut list = std::fs::read_to_string(&self.blocklist).unwrap_or_default();
        list.push_str(key);
        list.push('\n');
        let _ = std::fs::write(&self.blocklist, list);
        let _ = std::fs::remove_file(&self.attempt);
    }

    fn is_blocked(&self, key: &str) -> bool {
        std::fs::read_to_string(&self.blocklist)
            .map(|list| list.lines().any(|line| line.trim() == key))
            .unwrap_or(false)
    }

    fn begin_attempt(&self, key: &str) {
        let _ = std::fs::write(&self.attempt, key);
    }

    fn end_attempt(&self) {
        let _ = std::fs::remove_file(&self.attempt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_preference_comes_first_then_the_rest() {
        let list = candidates(BackendPreference::Gl);
        assert_eq!(list[0].0, "gl");
        assert!(list.len() >= 2, "falls back past the preference");
        let names: Vec<_> = list.iter().map(|(n, _)| *n).collect();
        let mut deduped = names.clone();
        deduped.dedup();
        assert_eq!(names.len(), deduped.len(), "no backend tried twice");
    }

    #[test]
    fn crash_guard_blocklists_an_interrupted_attempt() {
        let dir = std::env::temp_dir().join(format!("gpu-guard-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let guard = CrashGuard::new(&dir);
        guard.begin_attempt("vulkan|Test GPU|1.0");
        // Simulate the process dying here, then a fresh start:
        let guard = CrashGuard::new(&dir);
        guard.recover_from_previous_crash();
        assert!(guard.is_blocked("vulkan|Test GPU|1.0"));
        assert!(
            !guard.is_blocked("vulkan|Test GPU|2.0"),
            "a driver update gets a fresh try"
        );
        assert!(!guard.attempt.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn completed_attempt_is_not_blocklisted() {
        let dir = std::env::temp_dir().join(format!("gpu-guard-ok-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let guard = CrashGuard::new(&dir);
        guard.begin_attempt("dx12|Test GPU|1.0");
        guard.end_attempt();
        guard.recover_from_previous_crash();
        assert!(!guard.is_blocked("dx12|Test GPU|1.0"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
