//! The presentation scene (the name is historical: it began as the look
//! test). Its own ECS world, shown in the inspector as "scene", holds what
//! is drawn but is not game state: the ship's visual parts (a ship root with
//! one child per layout solid and ladder, copying the sim ship's pose each
//! tick), the player's body box (seen from the overview), and the overview
//! camera. It fills the snapshot: camera, starlight, fog, sea, sky, and
//! meshes. There is no moon (D-095): the ship's surfaces are lit by their
//! baked light, mixed each frame by which switches are on (D-109), and what
//! isn't baked (figures, crates, instruments) by the grid of baked light
//! where it is (D-110). It also draws Jerry's glow over the sky and fog
//! (D-102).

use bevy_reflect::Reflect;
use engine_assets::mesh::{MeshBuilder, cuboid};
use engine_assets::{Assets, Mesh};

use engine_core::math::{DVec3, Mat4, Vec3};
use engine_core::memory::{self, Category};
use engine_ecs::{Entity, World};
use engine_render_api::{
    Camera, ChannelLight, DirectionalLight, DrawLight, DryBox, Fog, Glow, Hidden, Lighting, Look,
    MeshInstance, RenderSnapshot, Sky, Stars, Water, extract_meshes_lit,
};
use engine_scene::{
    GlobalTransform, Name, PreviousGlobalTransform, Transform, TransformPropagation,
    insert_transform, record_previous_transforms, set_parent,
};
use serde::{Deserialize, Serialize};
use tcs_sim::layout::ShipLayout;
use tcs_sim::sea::SeaState;
use tcs_sim::systems::LightsConfig;

/// `config/look_test.ron`. Fog distances come from the sea state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LookTestConfig {
    pub camera_position: (f32, f32, f32),
    pub camera_target: (f32, f32, f32),
    pub fov_degrees: f32,
    /// How far the camera can see at all, in meters (beyond the fog).
    pub view_distance: f32,
    pub fog_color: String,
    pub sky_color: String,
    /// Starlight (there is no moon): an ambient (none by default) and a very
    /// faint light from high above, so shapes read and nothing more (D-101).
    pub ambient: f32,
    pub starlight_direction: (f32, f32, f32),
    pub starlight_intensity: f32,
    /// Light the ship's lights add, while any is on, to what isn't baked,
    /// when there is no grid of baked light to light it by (a bake that
    /// doesn't match the ship). Baked surfaces use `sky_light` and
    /// `lamp_light` (D-109); the rest `figure_light` (D-110).
    pub ship_light: f32,
    /// Baked light (D-109): how bright the open sky is on the ship's
    /// surfaces (their share of the sky times this), and how bright the
    /// lamps are while their switch is on (their baked light times this).
    pub sky_light: f32,
    pub lamp_light: f32,
    /// How bright the lamps make what isn't baked (figures, crates,
    /// instruments, the weapon in hand): the grid of baked light where it
    /// is, times this, while its switch is on (D-110).
    pub figure_light: f32,
    /// The colors of starlight and of the ship's lights: tint names from
    /// `look.ron` (D-100).
    pub starlight_tint: String,
    pub ship_light_tint: String,
    /// The sky ramp spans this many degrees above the horizon.
    pub sky_gradient_degrees: f32,
    pub star_count: u32,
    pub star_seed: u32,
    pub star_min_elevation_degrees: f32,
    /// Average twinkles per second.
    pub star_twinkle_hz: f32,
    /// The ship's surfaces are split into cells no bigger than this, meters,
    /// so baked light can change across them (D-105, D-107). 0 keeps each
    /// face whole.
    pub light_cell: f32,
    /// How the ship's light is baked (D-108).
    pub bake: crate::light::BakeConfig,
    /// The lanterns drawn at the ship's lamps (D-111).
    pub lanterns: LanternConfig,
}

/// The lanterns drawn at the ship's lamps (`look_test.ron`, `lanterns`;
/// D-111): a glass box centered on each lamp, an iron cap, and an iron rod
/// to the nearest solid, if one is close.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LanternConfig {
    /// The glass, meters (width, height, depth), centered on the lamp.
    pub glass: (f32, f32, f32),
    /// The rod reaches straight out (along the ship's axes) to the nearest
    /// solid within this many meters; with none that close, there is none.
    pub mount_reach: f32,
    /// How much distance fog the lit glass gets (1 as usual, 0 none), so the
    /// lanterns read through the fog.
    pub glow_fog: f32,
}

impl Default for LanternConfig {
    fn default() -> Self {
        Self {
            glass: (0.3, 0.4, 0.3),
            mount_reach: 1.0,
            glow_fog: 0.7,
        }
    }
}

/// A lantern's iron cap: how tall, and how far past the glass on each side,
/// meters; and how thick its rod is.
const CAP_HEIGHT: f32 = 0.06;
const CAP_OVERHANG: f32 = 0.04;
const ROD: f32 = 0.05;

impl Default for LookTestConfig {
    fn default() -> Self {
        Self {
            camera_position: (-26.0, 16.0, 26.0),
            camera_target: (0.0, 1.0, 0.0),
            fov_degrees: 70.0,
            view_distance: 3000.0,
            fog_color: "141a26".into(),
            sky_color: "0b0c10".into(),
            ambient: 0.0,
            starlight_direction: (0.2, -1.0, 0.3),
            starlight_intensity: 0.05,
            ship_light: 0.55,
            sky_light: 0.06,
            lamp_light: 1.0,
            figure_light: 0.9,
            starlight_tint: "starlight".into(),
            ship_light_tint: "lamplight".into(),
            sky_gradient_degrees: 35.0,
            star_count: 450,
            star_seed: 2026,
            star_min_elevation_degrees: 4.0,
            star_twinkle_hz: 0.6,
            light_cell: 0.75,
            bake: crate::light::BakeConfig::default(),
            lanterns: LanternConfig::default(),
        }
    }
}

/// The camera's lens.
#[derive(Debug, Clone, Copy, PartialEq, Reflect)]
pub struct Lens {
    pub fov_degrees: f32,
    /// How far the camera can see at all, in meters (beyond the fog).
    pub view_distance: f32,
}

/// A glow on the horizon toward a point in the world (Jerry's, D-102), as
/// the scene draws it over the sky and fog.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HorizonGlow {
    /// Where the glow comes from, in the world.
    pub at: DVec3,
    /// 0 to 1.
    pub strength: f32,
    pub width_degrees: f32,
    pub height_degrees: f32,
}

/// The player body box seen from the overview camera, meters.
const BODY_SIZE: Vec3 = Vec3::new(0.6, 1.75, 0.6);

pub struct LookTest {
    config: LookTestConfig,
    world: World,
    propagation: TransformPropagation,
    camera: Entity,
    /// The visual ship root; follows the sim ship.
    ship: Entity,
    /// The player's body box; follows the sim player.
    body: Entity,
    /// The hull's inside in ship space (center, half size): no sea there.
    dry: Option<(Vec3, Vec3)>,
    meshes: Assets<Mesh>,
    sea_ramp: u8,
    sky_ramp: u8,
    star_ramp: u8,
    /// The glow's ramp (none without one in the look), and the glow to
    /// draw (set each tick).
    glow_ramp: Option<u8>,
    horizon_glow: Option<HorizonGlow>,
    /// The look tints for starlight and the ship's lights.
    starlight_tint: u8,
    ship_light_tint: u8,
    fog_color: u8,
    sky_color: u8,
    /// What baked light falls on, in layout order (solids but lanterns, then
    /// ladders): entity, mesh, and center in ship space (D-108). And their
    /// bake, once there is one.
    baked: Vec<(Entity, engine_core::Handle<Mesh>, Vec3)>,
    light_bake: Option<engine_assets::LightBake>,
    /// Which light switches are on, a bit each (copied from the sim each
    /// tick, D-105).
    switches_on: u32,
    /// A lantern at each lamp (D-111).
    lanterns: Vec<Lantern>,
    /// The lanterns' glass, lit and dark (shared by all of them), and the
    /// lit glass's own light.
    lantern_lit: engine_core::Handle<Mesh>,
    lantern_dark: engine_core::Handle<Mesh>,
    lantern_glow: DrawLight,
}

/// A lantern's glass, glowing while its lamp's switch is on (D-111).
struct Lantern {
    glass: Entity,
    /// Its lamp's switch (none for a switch that doesn't exist: never lit).
    switch: Option<usize>,
}

impl LookTest {
    /// `layout` is the ship's layout from `config/ship.ron`; every solid and
    /// ladder becomes a visual part, and every lamp a lantern lit by its
    /// switch in `lights` (`voyage.ron`).
    pub fn new(
        config: LookTestConfig,
        look: &Look,
        layout: &ShipLayout,
        lights: &LightsConfig,
    ) -> Self {
        // Fall back to the first ramp when a name is missing (for example
        // with the built-in grey look), rather than failing.
        let ramp = |name: &str| look.ramp_id(name).unwrap_or(0);
        let color = |hex: &str| palette_index(look, hex);

        let mut world = World::new();
        let mut meshes = Assets::new();

        let camera = spawn(&mut world, "camera", camera_transform(&config));
        world.insert(
            camera,
            Lens {
                fov_degrees: config.fov_degrees,
                view_distance: config.view_distance,
            },
        );

        let ship = spawn(&mut world, "ship", Transform::IDENTITY);
        // The lanterns' glass (D-111), shared by all of them.
        let lc = &config.lanterns;
        let glass = Vec3::from(lc.glass);
        let (lantern_lit, lantern_dark) = {
            let _memory = memory::scope(Category::Meshes);
            (
                meshes.insert(cuboid(glass, ramp("lantern"))),
                meshes.insert(cuboid(glass, ramp("iron"))),
            )
        };
        let mut part = |world: &mut World, name: &str, center: Vec3, mesh: Mesh| {
            let e = spawn(world, name, Transform::from_translation(center.as_dvec3()));
            let mesh = {
                let _memory = memory::scope(Category::Meshes);
                meshes.insert(mesh)
            };
            world.insert(e, MeshInstance { mesh });
            set_parent(world, e, ship).expect("freshly spawned entities");
            (e, mesh)
        };
        // What baked light falls on (D-108, D-109): every solid, then every
        // ladder, in layout order: entity, mesh, and center in ship space.
        let mut baked = Vec::new();
        for solid in &layout.solids {
            let (min, max) = (Vec3::from(solid.min), Vec3::from(solid.max));
            let mesh = {
                let mut b = MeshBuilder::new();
                b.add_box_cells(
                    Vec3::ZERO,
                    max - min,
                    ramp(&solid.material),
                    config.light_cell,
                );
                b.build().expect("a box")
            };
            let (e, mesh) = part(&mut world, &solid.name, (min + max) * 0.5, mesh);
            baked.push((e, mesh, (min + max) * 0.5));
        }
        for ladder in &layout.ladders {
            let (min, max) = (Vec3::from(ladder.min), Vec3::from(ladder.max));
            let mesh = ladder_mesh(max - min, ramp("wood"));
            let center = (min + max) * 0.5;
            let (e, mesh) = part(&mut world, &ladder.name, center, mesh);
            baked.push((e, mesh, center));
        }
        // A lantern at each lamp (D-111): its glass (lit, or dark iron while
        // its switch is off), and as a second part its cap and rod. They
        // aren't baked or solid; the grid of baked light lights the iron.
        let solids: Vec<(Vec3, Vec3)> = layout
            .solids
            .iter()
            .map(|s| (Vec3::from(s.min), Vec3::from(s.max)))
            .collect();
        let lantern_glow = DrawLight {
            light: 0.0,
            fog: lc.glow_fog,
            tint: 0,
        };
        let mut lanterns = Vec::new();
        for lamp in &layout.lamps {
            let center = Vec3::from(lamp.position);
            let local = Transform::from_translation(center.as_dvec3());
            let e = spawn(&mut world, &lamp.name, local);
            world.insert(e, MeshInstance { mesh: lantern_lit });
            world.insert(e, lantern_glow);
            set_parent(&mut world, e, ship).expect("freshly spawned entities");
            let mut b = MeshBuilder::new();
            let cap = Vec3::new(
                glass.x + 2.0 * CAP_OVERHANG,
                CAP_HEIGHT,
                glass.z + 2.0 * CAP_OVERHANG,
            );
            b.add_box(Vec3::Y * (glass.y + CAP_HEIGHT) * 0.5, cap, ramp("iron"));
            let half = glass * 0.5;
            let fixture = (center - half, center + half + Vec3::Y * CAP_HEIGHT);
            if let Some((at, size)) = lantern_mount(center, fixture, &solids, lc.mount_reach) {
                b.add_box(at - center, size, ramp("iron"));
            }
            let mesh = b.build().expect("a box or two");
            part(&mut world, &format!("{} fixture", lamp.name), center, mesh);
            lanterns.push(Lantern {
                glass: e,
                switch: lights.switch_index(&lamp.switch),
            });
        }

        // The player's body: a box from the feet up, seen from the overview.
        let body = spawn(&mut world, "player_body", Transform::IDENTITY);
        let mesh = {
            let mut b = MeshBuilder::new();
            b.add_box(
                Vec3::new(0.0, BODY_SIZE.y / 2.0, 0.0),
                BODY_SIZE,
                ramp("signal_red"),
            );
            let _memory = memory::scope(Category::Meshes);
            meshes.insert(b.build().expect("one box"))
        };
        world.insert(body, MeshInstance { mesh });
        // Hidden in first person (the camera is inside it); see `show_body`.
        world.insert(body, Hidden);

        let mut propagation = TransformPropagation::new();
        propagation.run(&world);
        record_previous_transforms(&world);

        Self {
            sea_ramp: ramp("sea"),
            sky_ramp: ramp("sky"),
            star_ramp: ramp("stars"),
            glow_ramp: look.ramp_id("glow"),
            horizon_glow: None,
            starlight_tint: look.tint_id(&config.starlight_tint).unwrap_or(0),
            ship_light_tint: look.tint_id(&config.ship_light_tint).unwrap_or(0),
            fog_color: color(&config.fog_color),
            sky_color: color(&config.sky_color),
            switches_on: u32::MAX,
            lanterns,
            lantern_lit,
            lantern_dark,
            lantern_glow,
            baked,
            light_bake: None,
            config,
            world,
            propagation,
            camera,
            ship,
            body,
            dry: layout.dry_area.map(|d| {
                let (min, max) = (Vec3::from(d.min), Vec3::from(d.max));
                ((min + max) * 0.5, (max - min) * 0.5)
            }),
            meshes,
        }
    }

    pub fn meshes(&self) -> &Assets<Mesh> {
        &self.meshes
    }

    /// What baked light falls on, in layout order (the solids but the
    /// lanterns, then the ladders): each mesh and its center in ship space
    /// (D-108).
    pub fn baked_surfaces(&self) -> impl Iterator<Item = (&Mesh, Vec3)> {
        self.baked
            .iter()
            .filter_map(|&(_, mesh, center)| Some((self.meshes.get(mesh)?, center)))
    }

    /// The ship's light bake, matching `baked_surfaces` (D-109): each
    /// surface's mesh takes its baked light, and is lit by it (and the
    /// frame's channels) instead of `ship_light`. A bake that doesn't match
    /// the surfaces is kept for the inspector but not drawn.
    pub fn set_light_bake(&mut self, bake: engine_assets::LightBake) {
        if bake.meshes.len() == self.baked.len() {
            for (&(e, mesh, _), light) in self.baked.iter().zip(&bake.meshes) {
                let Some(m) = self.meshes.get_mut(mesh) else {
                    continue;
                };
                if light.len() != m.vertices.len() {
                    continue;
                }
                m.light = light.clone();
                // Lit by its bake alone: no `ship_light` on top.
                self.world.insert(e, DrawLight::NONE);
            }
        } else {
            tracing::warn!("the light bake doesn't match the ship's surfaces; not drawn");
        }
        self.light_bake = Some(bake);
    }

    pub fn light_bake(&self) -> Option<&engine_assets::LightBake> {
        self.light_bake.as_ref()
    }

    /// The visual ship root (follows the sim ship): parent of ship parts.
    pub fn ship_root(&self) -> Entity {
        self.ship
    }

    /// Adds a mesh to the scene's store, for parts that swap meshes.
    pub fn add_mesh(&mut self, mesh: Mesh) -> engine_core::Handle<Mesh> {
        let _memory = memory::scope(Category::Meshes);
        self.meshes.insert(mesh)
    }

    /// Adds a part under `parent` (the ship root, or another part) at
    /// `local`, drawn with `mesh` if given (a pivot otherwise).
    pub fn add_part(
        &mut self,
        name: &str,
        parent: Entity,
        local: Transform,
        mesh: Option<engine_core::Handle<Mesh>>,
    ) -> Entity {
        let e = spawn(&mut self.world, name, local);
        if let Some(mesh) = mesh {
            self.world.insert(e, MeshInstance { mesh });
        }
        set_parent(&mut self.world, e, parent).expect("freshly spawned entities");
        e
    }

    /// Adds a pivot that belongs to no part of the ship (it doesn't ride its
    /// pitch and roll), at `local` in the world: parts can hang off it.
    pub fn add_root(&mut self, name: &str, local: Transform) -> Entity {
        spawn(&mut self.world, name, local)
    }

    /// Shows or hides the player's body box (shown from the overview
    /// camera).
    pub fn show_body(&mut self, visible: bool) {
        if visible {
            self.world.remove::<Hidden>(self.body);
        } else {
            self.world.insert(self.body, Hidden);
        }
    }

    /// All of the ship's lights on or off (the views in tests).
    #[cfg(test)]
    pub fn set_lights(&mut self, on: bool) {
        self.set_switches(if on { u32::MAX } else { 0 });
    }

    /// Which light switches are on, a bit each (`ShipLights::on`, D-105):
    /// the baked light's channels follow them, and each lantern glows while
    /// its own switch is on (D-111).
    pub fn set_switches(&mut self, on: u32) {
        let changed = self.switches_on ^ on;
        self.switches_on = on;
        let bit = |switch: usize| 1u32.checked_shl(switch as u32).unwrap_or(0);
        for lantern in &self.lanterns {
            let Some(switch) = lantern.switch else {
                continue;
            };
            if changed & bit(switch) == 0 {
                continue;
            }
            let e = lantern.glass;
            if on & bit(switch) != 0 {
                self.world.insert(
                    e,
                    MeshInstance {
                        mesh: self.lantern_lit,
                    },
                );
                self.world.insert(e, self.lantern_glow);
            } else {
                // Dark iron, lit like the rest of what isn't baked.
                self.world.insert(
                    e,
                    MeshInstance {
                        mesh: self.lantern_dark,
                    },
                );
                self.world.remove::<DrawLight>(e);
            }
        }
    }

    /// The light the ship's lights add right now (`ship_light`, in their
    /// color, while they are on; nothing while they are off), for everything
    /// drawn on the ship.
    pub fn ship_light(&self) -> DrawLight {
        DrawLight {
            light: if self.switches_on != 0 {
                self.config.ship_light
            } else {
                0.0
            },
            fog: 1.0,
            tint: self.ship_light_tint,
        }
    }

    /// The ship's pose `alpha` of the way from the last tick to this one.
    fn ship_pose(&self, alpha: f32) -> GlobalTransform {
        match (
            self.world.get::<GlobalTransform>(self.ship),
            self.world.get::<PreviousGlobalTransform>(self.ship),
        ) {
            (Some(current), Some(previous)) => current.interpolate_from(&previous.0, alpha),
            (Some(current), None) => *current,
            _ => GlobalTransform::IDENTITY,
        }
    }

    /// The light the ship's lights add at `at` in the world (D-110), with
    /// the ship at `ship`: from the grid of baked light, the lamps of every
    /// switch that is on, times `figure_light`, in their color. The grid's
    /// sky is left out: the scene's starlight already lights what isn't
    /// baked. Without a grid, `ship_light` everywhere.
    fn light_at(&self, at: DVec3, ship: &GlobalTransform) -> DrawLight {
        let Some(grid) = self.light_bake.as_ref().and_then(|b| b.grid.as_ref()) else {
            return self.ship_light();
        };
        if self.switches_on == 0 {
            return self.ship_light();
        }
        let local = ship.rotation().as_dquat().inverse() * (at - ship.translation());
        let levels = grid.sample(local.as_vec3());
        let lamps: f32 = levels
            .iter()
            .enumerate()
            .skip(1)
            .filter(|&(i, _)| self.switches_on & (1 << (i - 1)) != 0)
            .map(|(_, level)| level)
            .sum();
        DrawLight {
            light: lamps * self.config.figure_light,
            fog: 1.0,
            tint: self.ship_light_tint,
        }
    }

    /// The light the ship's lights add at `at` in the world right now
    /// (`alpha` between ticks), for things drawn straight into the snapshot
    /// (the weapon in hand).
    pub fn light_at_world(&self, at: DVec3, alpha: f32) -> DrawLight {
        self.light_at(at, &self.ship_pose(alpha))
    }

    /// The baked light's channels now (D-109): channel 0, the sky, at
    /// `sky_light` in starlight; channel `1 + i`, switch `i`'s lamps, at
    /// `lamp_light` in the ship's light color while it is on.
    fn channels(&self) -> [ChannelLight; engine_assets::LIGHT_CHANNELS] {
        let mut channels = [ChannelLight::default(); engine_assets::LIGHT_CHANNELS];
        channels[0] = ChannelLight {
            scale: self.config.sky_light,
            tint: self.starlight_tint,
        };
        for (i, c) in channels.iter_mut().enumerate().skip(1) {
            let on = self.switches_on & (1 << (i - 1)) != 0;
            *c = ChannelLight {
                scale: if on { self.config.lamp_light } else { 0.0 },
                tint: self.ship_light_tint,
            };
        }
        channels
    }

    /// The scene's entities.
    pub fn world(&self) -> &World {
        &self.world
    }

    /// The scene's entities, to change (the inspector, live settings).
    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    /// Follows the sim after one of its ticks: the visual ship takes the sim
    /// ship's world pose, and the player's body box the player's.
    pub fn tick(&mut self, ship_pose: &GlobalTransform, player_pose: &GlobalTransform) {
        record_previous_transforms(&self.world);
        if let Some(transform) = self.world.get_mut::<Transform>(self.ship) {
            *transform = ship_pose.0;
        }
        if let Some(transform) = self.world.get_mut::<Transform>(self.body) {
            *transform = player_pose.0;
        }
        self.propagation.run(&self.world);
    }

    /// Fills the snapshot. `alpha` blends between the last two ticks; `t`
    /// is the matching (interpolated) sim time in seconds, for the sea and
    /// stars; `sea` is the current sea state. `first_person` is the
    /// player's camera; `None` shows the fixed overview camera.
    pub fn extract(
        &self,
        alpha: f32,
        t: f64,
        sea: &SeaState,
        first_person: Option<Camera>,
        snapshot: &mut RenderSnapshot,
    ) {
        let c = &self.config;
        snapshot.camera = first_person.unwrap_or_else(|| self.overview_camera(alpha));
        let eye = snapshot.camera.world_position;
        snapshot.lighting = Lighting {
            ambient: c.ambient,
            directional: Some(DirectionalLight {
                direction: Vec3::from(c.starlight_direction).normalize_or(Vec3::NEG_Y),
                intensity: c.starlight_intensity,
            }),
            tint: self.starlight_tint,
            channels: self.channels(),
        };
        snapshot.fog = Fog {
            start: sea.fog_start,
            end: sea.fog_end,
            color: self.fog_color,
        };
        snapshot.clear_color = self.sky_color;
        snapshot.water = Some(Water {
            center: eye,
            waves: sea.waves,
            time: t,
            ramp: self.sea_ramp,
            dry: self.dry_box(alpha),
        });
        snapshot.sky = Some(Sky {
            ramp: self.sky_ramp,
            gradient_degrees: c.sky_gradient_degrees,
            haze: sea.sky_haze,
            stars: Some(Stars {
                ramp: self.star_ramp,
                count: c.star_count,
                seed: c.star_seed,
                min_elevation_degrees: c.star_min_elevation_degrees,
                visibility: sea.star_visibility,
                twinkle_hz: c.star_twinkle_hz,
                time: t,
            }),
        });

        snapshot.glow = match (self.horizon_glow, self.glow_ramp) {
            (Some(g), Some(ramp)) if g.strength > 0.0 => Some(Glow {
                toward: (g.at - eye).as_vec3(),
                strength: g.strength,
                width_degrees: g.width_degrees,
                height_degrees: g.height_degrees,
                ramp,
            }),
            _ => None,
        };

        let ship = self.ship_pose(alpha);
        extract_meshes_lit(
            &self.world,
            alpha,
            eye,
            |at| self.light_at(at, &ship),
            snapshot,
        );
    }

    /// The glow on the horizon to draw from now on, if any (D-102).
    pub fn set_horizon_glow(&mut self, glow: Option<HorizonGlow>) {
        self.horizon_glow = glow;
    }

    /// The hull's dry box in the world, following the visual ship.
    fn dry_box(&self, alpha: f32) -> Option<DryBox> {
        let (center, half) = self.dry?;
        let current = self.world.get::<GlobalTransform>(self.ship)?;
        let previous = self.world.get::<PreviousGlobalTransform>(self.ship)?;
        let ship = current.interpolate_from(&previous.0, alpha);
        Some(DryBox {
            center: ship.transform_point(center.as_dvec3()),
            rotation: ship.rotation(),
            half_extents: half,
        })
    }

    /// The fixed camera overlooking the ship.
    fn overview_camera(&self, alpha: f32) -> Camera {
        let pose = match (
            self.world.get::<GlobalTransform>(self.camera),
            self.world.get::<PreviousGlobalTransform>(self.camera),
        ) {
            (Some(current), Some(previous)) => current.interpolate_from(&previous.0, alpha),
            _ => GlobalTransform::IDENTITY,
        };
        let lens = self.world.get::<Lens>(self.camera).map(|l| *l);
        let lens = lens.unwrap_or(Lens {
            fov_degrees: self.config.fov_degrees,
            view_distance: self.config.view_distance,
        });
        Camera {
            world_position: pose.translation(),
            rotation: pose.rotation(),
            fov_y: lens.fov_degrees.to_radians(),
            far: lens.view_distance,
            ..Camera::default()
        }
    }
}

/// The rod holding a lantern (D-111): straight out from the fixture (its box
/// from `min` to `max`, around `center`) along one of the ship's axes to the
/// nearest solid face within `reach`, as its center and size. None when no
/// solid is that close, or the fixture already rests against one.
fn lantern_mount(
    center: Vec3,
    (min, max): (Vec3, Vec3),
    solids: &[(Vec3, Vec3)],
    reach: f32,
) -> Option<(Vec3, Vec3)> {
    let mut best: Option<(f32, usize, f32)> = None;
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        for sign in [-1.0f32, 1.0] {
            let from = if sign > 0.0 { max[axis] } else { min[axis] };
            for &(lo, hi) in solids {
                // The rod runs along the fixture's center line.
                let across = |a: usize| lo[a] < center[a] && center[a] < hi[a];
                if !(across(u) && across(v)) {
                    continue;
                }
                let face = if sign > 0.0 { lo[axis] } else { hi[axis] };
                let gap = (face - from) * sign;
                if (-1e-4..=reach).contains(&gap) && best.is_none_or(|(g, ..)| gap < g) {
                    best = Some((gap, axis, sign));
                }
            }
        }
    }
    let (gap, axis, sign) = best?;
    if gap < 0.01 {
        return None;
    }
    let from = if sign > 0.0 { max[axis] } else { min[axis] };
    let mut at = center;
    at[axis] = from + sign * gap * 0.5;
    let mut size = Vec3::splat(ROD);
    size[axis] = gap;
    Some((at, size))
}

/// Spawns a named entity with a transform and the previous-tick transform
/// used for interpolation.
fn spawn(world: &mut World, name: &str, transform: Transform) -> Entity {
    let e = world.spawn();
    world.insert(e, Name::new(name));
    insert_transform(world, e, transform);
    world.insert(e, PreviousGlobalTransform(GlobalTransform(transform)));
    e
}

/// Two rails and evenly spaced rungs filling a ladder volume of `size`,
/// centered on the origin. The rungs span the volume's wider horizontal
/// side.
fn ladder_mesh(size: Vec3, ramp: u8) -> Mesh {
    const RAIL: f32 = 0.08;
    const RUNG: f32 = 0.05;
    const RUNG_SPACING: f32 = 0.35;
    let along_x = size.x >= size.z;
    let width = if along_x { size.x } else { size.z };
    let side = |offset: f32| {
        if along_x {
            Vec3::new(offset, 0.0, 0.0)
        } else {
            Vec3::new(0.0, 0.0, offset)
        }
    };
    let rail_size = Vec3::new(RAIL, size.y, RAIL);
    let rung_size = if along_x {
        Vec3::new(width, RUNG, RUNG)
    } else {
        Vec3::new(RUNG, RUNG, width)
    };
    let mut b = MeshBuilder::new();
    let edge = width / 2.0 - RAIL / 2.0;
    b.add_box(side(-edge), rail_size, ramp);
    b.add_box(side(edge), rail_size, ramp);
    let mut y = -size.y / 2.0 + RUNG_SPACING;
    while y < size.y / 2.0 {
        b.add_box(Vec3::Y * y, rung_size, ramp);
        y += RUNG_SPACING;
    }
    b.build()
        .expect("a ladder stays far below the vertex limit")
}

/// The fixed camera: at `camera_position`, looking at `camera_target`.
fn camera_transform(c: &LookTestConfig) -> Transform {
    let eye = Vec3::from(c.camera_position);
    let forward = (Vec3::from(c.camera_target) - eye).normalize_or(Vec3::NEG_Z);
    let view = Mat4::look_to_rh(Vec3::ZERO, forward, Vec3::Y);
    let (_, rotation, _) = view.inverse().to_scale_rotation_translation();
    Transform::from_translation(eye.as_dvec3()).with_rotation(rotation)
}

/// Palette index of the color nearest `"rrggbb"` (D-100: every color snaps
/// to the look's palette).
pub fn palette_index(look: &Look, hex: &str) -> u8 {
    let parse = |i: usize| u8::from_str_radix(hex.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    let rgb = [parse(0), parse(2), parse(4)];
    look.nearest(rgb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_look_test_config_is_valid() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config/look_test.ron");
        let _: LookTestConfig = engine_core::config::load_ron(&path).unwrap();
    }

    fn sim() -> tcs_sim::Sim {
        use tcs_sim::sea::{SeaStates, SeaStatesConfig};
        tcs_sim::Sim::new(tcs_sim::SimConfig {
            seas: SeaStates::new(&SeaStatesConfig::default()).unwrap(),
            ship: shipped_ship(),
            player: tcs_sim::player::PlayerConfig::default(),
            voyage: tcs_sim::voyage::VoyageConfig::default(),
            skeletons: tcs_sim::skeleton::SkeletonConfig::default(),
            weapons: tcs_sim::weapons::WeaponsConfig::default(),
            cameras: tcs_sim::cameras::CamerasConfig::default(),
            jerry: tcs_sim::jerry::JerryConfig::default(),
            seed: 1,
        })
        .unwrap()
    }

    #[test]
    fn a_lantern_hangs_from_what_is_nearest_or_rests_on_it() {
        let fixture = |c: Vec3| (c - Vec3::splat(0.2), c + Vec3::splat(0.2));
        // Under a deck 0.5 m above its top: a rod straight up.
        let deck = (Vec3::new(-5.0, 2.0, -5.0), Vec3::new(5.0, 2.2, 5.0));
        let c = Vec3::new(0.0, 1.3, 0.0);
        let (at, size) = lantern_mount(c, fixture(c), &[deck], 1.0).unwrap();
        assert!((at - Vec3::new(0.0, 1.75, 0.0)).length() < 1e-5);
        assert!((size - Vec3::new(ROD, 0.5, ROD)).length() < 1e-5);
        // A wall nearer to one side wins: a bracket out to it.
        let wall = (Vec3::new(0.5, 0.0, -5.0), Vec3::new(0.7, 3.0, 5.0));
        let (at, size) = lantern_mount(c, fixture(c), &[deck, wall], 1.0).unwrap();
        assert!((at - Vec3::new(0.35, 1.3, 0.0)).length() < 1e-5);
        assert!((size.x - 0.3).abs() < 1e-5);
        // Resting on the deck: no rod.
        let c = Vec3::new(0.0, 2.4, 0.0);
        assert!(lantern_mount(c, fixture(c), &[deck], 1.0).is_none());
        // Nothing within reach, or off to the side: none.
        let c = Vec3::new(0.0, 0.0, 0.0);
        assert!(lantern_mount(c, fixture(c), &[deck], 1.0).is_none());
        let c = Vec3::new(6.0, 1.3, 0.0);
        assert!(lantern_mount(c, fixture(c), &[deck], 1.0).is_none());
    }

    /// No lantern on the ship floats: each has a rod, or rests on top of
    /// something.
    #[test]
    fn every_lantern_on_the_ship_is_held_up() {
        let config = LanternConfig::default();
        let ship = shipped_ship();
        let solids: Vec<(Vec3, Vec3)> = ship
            .layout
            .solids
            .iter()
            .map(|s| (Vec3::from(s.min), Vec3::from(s.max)))
            .collect();
        let half = Vec3::from(config.glass) * 0.5;
        for lamp in &ship.layout.lamps {
            let c = Vec3::from(lamp.position);
            let fixture = (c - half, c + half + Vec3::Y * CAP_HEIGHT);
            let rod = lantern_mount(c, fixture, &solids, config.mount_reach);
            let resting = solids.iter().any(|(lo, hi)| {
                (hi.y - fixture.0.y).abs() < 0.01
                    && (lo.x..hi.x).contains(&c.x)
                    && (lo.z..hi.z).contains(&c.z)
            });
            assert!(rod.is_some() || resting, "{} floats", lamp.name);
            // And no lantern is inside a solid.
            assert!(
                !solids
                    .iter()
                    .any(|(lo, hi)| c.cmpgt(*lo).all() && c.cmplt(*hi).all()),
                "{} is inside a solid",
                lamp.name
            );
        }
    }

    #[test]
    fn each_lantern_glows_while_its_own_switch_is_on() {
        let look = Look::new(&engine_render_api::LookConfig::fallback()).unwrap();
        let ship = shipped_ship();
        let lights = tcs_sim::voyage::VoyageConfig::default().lights;
        let mut scene = LookTest::new(LookTestConfig::default(), &look, &ship.layout, &lights);
        assert_eq!(scene.lanterns.len(), ship.layout.lamps.len());
        let bridge = lights.switch_index("bridge").unwrap();
        let glowing = |scene: &LookTest| -> Vec<bool> {
            scene
                .lanterns
                .iter()
                .map(|l| {
                    let mesh = scene.world.get::<MeshInstance>(l.glass).unwrap().mesh;
                    let lit = mesh == scene.lantern_lit;
                    assert_eq!(lit, scene.world.get::<DrawLight>(l.glass).is_some());
                    lit
                })
                .collect()
        };
        assert!(glowing(&scene).iter().all(|&g| g));
        scene.set_switches(1 << bridge);
        for (lit, lamp) in glowing(&scene).into_iter().zip(&ship.layout.lamps) {
            assert_eq!(lit, lamp.switch == "bridge", "{}", lamp.name);
        }
        scene.set_switches(0);
        assert!(glowing(&scene).iter().all(|&g| !g));
        scene.set_switches(u32::MAX);
        assert!(glowing(&scene).iter().all(|&g| g));
    }

    fn shipped_ship() -> tcs_sim::ship::ShipConfig {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config/ship.ron");
        engine_core::config::load_ron(&path).unwrap()
    }

    /// Handoff section 13: no per-frame heap allocations in the sim or render
    /// extraction. Uses the real counting allocator (installed by `main.rs`
    /// in dev-tools builds), counting this thread's allocations under a
    /// category nothing else uses, so tests on other threads don't interfere.
    #[cfg(feature = "dev-tools")]
    #[test]
    fn ticks_and_extraction_do_not_allocate_after_warm_up() {
        use engine_render_api::LookConfig;

        let look = Look::new(&LookConfig::fallback()).unwrap();
        let mut scene = LookTest::new(
            LookTestConfig::default(),
            &look,
            &shipped_ship().layout,
            &Default::default(),
        );
        let mut sim = sim();
        let mut snapshot = RenderSnapshot::default();
        let mut frame = |scene: &mut LookTest, sim: &mut tcs_sim::Sim| {
            sim.push_command(tcs_sim::Command::Player(tcs_sim::player::PlayerCommand {
                movement: engine_core::math::Vec2::new(0.3, 1.0),
                yaw: 0.5,
                ..Default::default()
            }));
            sim.tick(1.0 / 60.0);
            scene.tick(&crate::ship_pose(sim), &crate::player_pose(sim));
            snapshot.clear();
            scene.extract(0.5, sim.elapsed_seconds(), sim.sea(), None, &mut snapshot);
        };
        for _ in 0..10 {
            frame(&mut scene, &mut sim);
        }

        let counted = || memory::snapshot().unwrap().get(Category::Audio).allocations;
        let _audio = memory::scope(Category::Audio);
        let before = counted();
        for _ in 0..240 {
            frame(&mut scene, &mut sim);
        }
        assert_eq!(counted() - before, 0, "allocations in a tick or extract");
    }

    #[test]
    fn the_visual_ship_follows_the_sim_ship_between_ticks() {
        use engine_render_api::LookConfig;

        let look = Look::new(&LookConfig::fallback()).unwrap();
        let layout = shipped_ship().layout;
        let mut scene = LookTest::new(
            LookTestConfig::default(),
            &look,
            &layout,
            &Default::default(),
        );
        let sim = sim();

        // Camera, ship, player body, a named part per solid and ladder, and
        // two per lamp (the lantern's glass, and its cap and rod).
        let parts = layout.solids.len() + layout.ladders.len() + 2 * layout.lamps.len();
        assert_eq!(scene.world.entity_count(), 3 + parts);
        assert_eq!(scene.world.query::<&Name>().iter().count(), 3 + parts);

        let mut snapshot = RenderSnapshot::default();
        let hull_corner = |snapshot: &RenderSnapshot| {
            snapshot.draws[0]
                .model
                .transform_point3(Vec3::new(5.0, 3.0, 0.0))
        };
        scene.show_body(true);
        scene.tick(&GlobalTransform::IDENTITY, &GlobalTransform::IDENTITY);
        scene.show_body(true);
        scene.tick(&GlobalTransform::IDENTITY, &GlobalTransform::IDENTITY);
        scene.extract(1.0, 0.0, sim.sea(), None, &mut snapshot);
        assert_eq!(
            snapshot.draws.len(),
            parts + 1,
            "the overview shows the body"
        );
        let level = hull_corner(&snapshot);

        // The sim ship rolls 10 degrees and heaves up a meter.
        let rolled = GlobalTransform(
            Transform::from_translation(engine_core::math::DVec3::Y)
                .with_rotation(engine_core::math::Quat::from_rotation_z(0.17)),
        );
        scene.tick(&rolled, &GlobalTransform::IDENTITY);
        snapshot.clear();
        scene.extract(1.0, 0.0, sim.sea(), None, &mut snapshot);
        let moved = hull_corner(&snapshot);
        assert!(level.distance(moved) > 1.0, "{level} vs {moved}");

        // Halfway between the ticks is halfway along the way.
        snapshot.clear();
        scene.extract(0.5, 0.0, sim.sea(), None, &mut snapshot);
        let half = hull_corner(&snapshot);
        let (d0, d1) = (level.distance(half), moved.distance(half));
        assert!((d0 - d1).abs() < 0.05, "{d0} vs {d1}");
    }
}
