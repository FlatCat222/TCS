//! `RenderSnapshot`: everything a renderer needs for one frame, as plain data.
//!
//! The game extracts it from its world each frame; the renderer only reads
//! it. Positions are **camera-relative** `f32` (D-004): the camera sits at the
//! origin, and each draw's `model` matrix already has the camera's world
//! position subtracted (see `engine_scene::GlobalTransform::relative_matrix`).
//!
//! Keep one snapshot and call [`RenderSnapshot::clear`] each frame: the draw
//! list keeps its capacity, so extraction does not allocate after warm-up.

use engine_assets::Mesh;
use engine_core::Handle;
use engine_core::math::{DVec3, Mat4, Quat, Vec3};

/// The viewpoint. Sits at the origin of camera-relative space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// World position, for anything that needs it (sky, debugging). Draws are
    /// already relative to it.
    pub world_position: DVec3,
    /// Orientation in world space. Looks down -Z, +Y up, when identity.
    pub rotation: Quat,
    /// Vertical field of view in radians.
    pub fov_y: f32,
    pub near: f32,
    pub far: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            world_position: DVec3::ZERO,
            rotation: Quat::IDENTITY,
            fov_y: 70f32.to_radians(),
            near: 0.05,
            far: 1000.0,
        }
    }
}

impl Camera {
    /// World-to-view rotation (the camera is at the origin).
    pub fn view_matrix(&self) -> Mat4 {
        Mat4::from_quat(self.rotation.inverse())
    }

    /// Right-handed perspective projection with a 0..1 depth range (wgpu and
    /// D3D convention).
    pub fn projection_matrix(&self, aspect: f32) -> Mat4 {
        Mat4::perspective_rh(self.fov_y, aspect, self.near, self.far)
    }
}

/// One mesh to draw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawItem {
    pub mesh: Handle<Mesh>,
    /// Model-to-camera-relative-world matrix.
    pub model: Mat4,
    /// Light added to this mesh's surfaces on top of the scene's lighting
    /// (`look::light_level`), before the ramp step: for example the ship's
    /// own lights, which light the ship and not the sea (D-095). 0 for none.
    pub light: f32,
    /// How much distance fog this mesh gets: 1 as usual, 0 none (something
    /// that glows through the fog, like a fire far off). The unbanded fog
    /// factor is multiplied by it.
    pub fog: f32,
    /// The color of the draw's own light (a look tint), used where its own
    /// light is stronger than the scene's (`look::draw_light`).
    pub tint: u8,
}

impl DrawItem {
    /// `mesh` at `model`, lit by the scene alone, with the usual fog.
    pub fn new(mesh: Handle<Mesh>, model: Mat4) -> Self {
        Self {
            mesh,
            model,
            light: 0.0,
            fog: 1.0,
            tint: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DirectionalLight {
    /// Direction the light travels (from the light toward the scene).
    pub direction: Vec3,
    pub intensity: f32,
}

/// Scene lighting for the retro path. See `look::light_level` for how it
/// becomes a ramp step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lighting {
    pub ambient: f32,
    pub directional: Option<DirectionalLight>,
    /// The color of the scene's light (a look tint; 0 is white).
    pub tint: u8,
    /// How bright each channel of baked light is now, and its color
    /// (D-109). A baked mesh (`Mesh::light`) is lit by these instead of
    /// `ambient` and `directional`: see `look::baked_light`. All dark by
    /// default.
    pub channels: [ChannelLight; engine_assets::LIGHT_CHANNELS],
}

/// One channel of baked light as it is now (D-109).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ChannelLight {
    /// Multiplies the channel's baked levels: 0 when its lights are off.
    pub scale: f32,
    /// Its light's color (a look tint).
    pub tint: u8,
}

impl Default for Lighting {
    fn default() -> Self {
        Self {
            ambient: 0.35,
            directional: Some(DirectionalLight {
                direction: Vec3::new(-0.4, -1.0, -0.3),
                intensity: 0.65,
            }),
            tint: 0,
            channels: [ChannelLight::default(); engine_assets::LIGHT_CHANNELS],
        }
    }
}

/// Distance fog. See `look::fog_factor` and `Look::shade`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fog {
    /// Distance where fog starts.
    pub start: f32,
    /// Distance where fog is complete.
    pub end: f32,
    /// Palette index of the fog color.
    pub color: u8,
}

impl Default for Fog {
    fn default() -> Self {
        Self {
            start: 20.0,
            end: 120.0,
            color: 0,
        }
    }
}

/// One frame's worth of render input.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RenderSnapshot {
    pub camera: Camera,
    pub draws: Vec<DrawItem>,
    pub lighting: Lighting,
    pub fog: Fog,
    /// Palette index for pixels nothing covers.
    pub clear_color: u8,
    /// The sea, if any.
    pub water: Option<crate::Water>,
    /// The sky, if any (otherwise uncovered pixels show `clear_color`).
    pub sky: Option<crate::Sky>,
    /// A glow on the horizon tinting the sky and the fog (D-102), if any.
    /// Part of the scene: set it each frame (it is not reset by `clear`).
    pub glow: Option<crate::Glow>,
    /// A cheap-video look over the scene, under the UI (D-087); none for a
    /// clean picture. Reset by [`clear`](Self::clear) each frame.
    pub vhs: Option<crate::Vhs>,
    /// In-game UI drawn over the scene at the internal resolution (D-077).
    pub ui: crate::UiLayer,
}

impl RenderSnapshot {
    /// Empties the per-frame lists, keeping their capacity, and turns the
    /// cheap-video look off.
    pub fn clear(&mut self) {
        self.draws.clear();
        self.ui.clear();
        self.vhs = None;
    }

    /// Copies `other`'s scene (camera, draws, lighting, fog, clear color,
    /// water, sky, glow) into this one, leaving this one's UI and cheap-video
    /// look alone. Reuses the draw list's capacity, so holding a frame (a
    /// low-frame-rate view) and showing it again costs no allocation once
    /// warmed up.
    pub fn copy_scene_from(&mut self, other: &Self) {
        self.camera = other.camera;
        self.draws.clear();
        self.draws.extend_from_slice(&other.draws);
        self.lighting = other.lighting;
        self.fog = other.fog;
        self.clear_color = other.clear_color;
        self.water = other.water;
        self.sky = other.sky;
        self.glow = other.glow;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_keeps_capacity() {
        let mut s = RenderSnapshot::default();
        s.draws
            .extend((0..100).map(|i| DrawItem::new(Handle::from_raw(i, 0), Mat4::IDENTITY)));
        let cap = s.draws.capacity();
        s.clear();
        assert!(s.draws.is_empty());
        assert_eq!(s.draws.capacity(), cap);
    }

    #[test]
    fn copying_a_scene_keeps_the_ui_and_the_capacity() {
        let mut held = RenderSnapshot::default();
        held.draws
            .extend((0..10).map(|i| DrawItem::new(Handle::from_raw(i, 0), Mat4::IDENTITY)));
        held.clear_color = 7;
        let mut frame = RenderSnapshot::default();
        frame.draws.reserve(100);
        frame.ui.rect(crate::Anchor::TopLeft, (0, 0), (4, 4), 1);
        let cap = frame.draws.capacity();
        frame.copy_scene_from(&held);
        assert_eq!(frame.draws, held.draws);
        assert_eq!(frame.clear_color, 7);
        assert_eq!(frame.ui.items().len(), 1, "its own UI stays");
        assert_eq!(frame.draws.capacity(), cap);
    }

    #[test]
    fn identity_camera_looks_down_negative_z() {
        let cam = Camera::default();
        let clip = cam.projection_matrix(16.0 / 9.0)
            * cam.view_matrix()
            * Vec3::new(0.0, 0.0, -10.0).extend(1.0);
        let ndc = clip.truncate() / clip.w;
        assert!(ndc.x.abs() < 1e-6 && ndc.y.abs() < 1e-6);
        assert!(
            (0.0..=1.0).contains(&ndc.z),
            "in front of the camera: z = {}",
            ndc.z
        );
    }
}
