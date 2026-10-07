//! The inspector's windows: performance and rendering, and the scene.

use bevy_reflect::TypePath;
use std::time::Instant;

use egui::{Color32, Context, Pos2, Sense, Stroke, Ui, Vec2};
use engine_core::memory::{Category, GAME_BUDGET, MemorySnapshot};
use engine_ecs::{Entity, World};
use engine_scene::{Children, GlobalTransform, Name, Parent, PreviousGlobalTransform};

use crate::{HISTORY, InspectorInput, Requests, UiState, edit};

/// Frame time that fills the graph's height, in ms (two 60 fps frames).
const GRAPH_MAX_MS: f32 = 33.3;

pub(crate) fn show(
    ctx: &Context,
    state: &mut UiState,
    input: &mut InspectorInput<'_>,
    requests: &mut Requests,
) {
    egui::Window::new("Performance")
        .default_pos([12.0, 12.0])
        .resizable(false)
        .show(ctx, |ui| performance(ui, state, input, requests));

    if !input.game_lines.is_empty() {
        egui::Window::new("Game")
            .default_pos([380.0, 310.0])
            .resizable(false)
            .show(ctx, |ui| {
                egui::Grid::new("game").num_columns(2).show(ui, |ui| {
                    for (label, value) in input.game_lines {
                        ui.label(*label);
                        ui.label(value);
                        ui.end_row();
                    }
                });
            });
    }

    egui::Window::new("Memory")
        .default_pos([380.0, 12.0])
        .resizable(false)
        .show(ctx, |ui| memory_panel(ui, state, input));

    egui::Window::new("Scene")
        .default_pos([12.0, 300.0])
        .default_width(320.0)
        .show(ctx, |ui| {
            if input.worlds.is_empty() {
                ui.label("This game has no world.");
                return;
            }
            ui.horizontal(|ui| {
                for (i, (name, _)) in input.worlds.iter().enumerate() {
                    if ui.selectable_label(state.world_tab == i, *name).clicked()
                        && state.world_tab != i
                    {
                        state.world_tab = i;
                        state.selected = None;
                    }
                }
            });
            state.world_tab = state.world_tab.min(input.worlds.len() - 1);
            ui.separator();
            let (_, world) = &mut input.worlds[state.world_tab];
            scene(ui, state, world);
        });
}

fn performance(ui: &mut Ui, state: &UiState, input: &InspectorInput<'_>, requests: &mut Requests) {
    let p = &input.perf;
    egui::Grid::new("perf").num_columns(2).show(ui, |ui| {
        let mut row = |name: &str, value: String| {
            ui.label(name);
            ui.label(value);
            ui.end_row();
        };
        row("fps", format!("{:.1}", p.fps));
        row(
            "frame ms",
            format!("{:.2} avg  {:.2} max", p.frame_ms_avg, p.frame_ms_max),
        );
        row(
            "sim",
            format!("{:.0} Hz  {:.1} ticks/s", p.tick_rate_hz, p.ticks_per_s),
        );
        row(
            "tick ms",
            format!("{:.3} avg  {:.3} max", p.tick_ms_avg, p.tick_ms_max),
        );
        row("dropped ms", format!("{:.1}", p.dropped_ms_total));
        for (name, world) in &input.worlds {
            row(
                &format!("{name} entities"),
                world.entity_count().to_string(),
            );
        }
    });
    frame_graph(ui, state);

    ui.separator();
    ui.label(input.gpu);
    let (w, h) = input.internal_resolution;
    ui.label(format!("internal resolution {w}x{h}"));
    ui.horizontal(|ui| {
        ui.label("render path");
        for &path in input.render_paths {
            if ui
                .selectable_label(path == input.active_path, path)
                .clicked()
                && path != input.active_path
            {
                requests.render_path = Some(path);
            }
        }
    });
}

/// Game-owned memory by category against the handoff budgets (section 13),
/// and what the OS reports for the whole process.
fn memory_panel(ui: &mut Ui, state: &mut UiState, input: &InspectorInput<'_>) {
    let Some(snapshot) = input.memory else {
        ui.label("Counting allocator not installed");
        ui.label("(build with the dev-tools feature).");
        process_rows(ui, input);
        return;
    };
    update_alloc_rates(state, &snapshot, Instant::now());

    egui::Grid::new("memory")
        .num_columns(5)
        .striped(true)
        .show(ui, |ui| {
            for heading in ["", "now", "peak", "budget", "allocs/s"] {
                ui.label(heading);
            }
            ui.end_row();
            for category in Category::ALL {
                let stats = snapshot.get(category);
                ui.label(category.name());
                let now = bytes(stats.current);
                match category.budget() {
                    Some(budget) if stats.current > budget => {
                        ui.colored_label(Color32::LIGHT_RED, now);
                    }
                    _ => {
                        ui.label(now);
                    }
                }
                ui.label(bytes(stats.peak));
                ui.label(category.budget().map_or("-".to_owned(), bytes));
                ui.label(format!("{:.0}", state.alloc_rates[category as usize]));
                ui.end_row();
            }
        });
    ui.separator();
    let game = snapshot.game_owned();
    let text = format!("game-owned {} of {}", bytes(game), bytes(GAME_BUDGET));
    if game > GAME_BUDGET {
        ui.colored_label(Color32::LIGHT_RED, text);
    } else {
        ui.label(text);
    }
    process_rows(ui, input);
}

fn process_rows(ui: &mut Ui, input: &InspectorInput<'_>) {
    match input.process_memory {
        Some(p) => {
            ui.label(format!(
                "process working set {} (budget 250 MB)",
                bytes(p.working_set)
            ));
            ui.label(format!("process committed {}", bytes(p.committed)));
        }
        None => {
            ui.label("process memory not reported yet");
        }
    }
}

/// Recomputes allocations per second once a full second has passed.
fn update_alloc_rates(state: &mut UiState, snapshot: &MemorySnapshot, now: Instant) {
    let Some((start, then)) = state.rate_window else {
        state.rate_window = Some((now, *snapshot));
        return;
    };
    let seconds = now.duration_since(start).as_secs_f64();
    if seconds < 1.0 {
        return;
    }
    for category in Category::ALL {
        let i = category as usize;
        let count = snapshot.categories[i].allocations - then.categories[i].allocations;
        state.alloc_rates[i] = count as f64 / seconds;
    }
    state.rate_window = Some((now, *snapshot));
}

/// Bytes with a unit that keeps small numbers readable.
fn bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KIB * KIB {
        format!("{:.1} KiB", b / KIB)
    } else {
        format!("{:.2} MiB", b / (KIB * KIB))
    }
}

/// The last few seconds of frame times, oldest on the left, with a line at
/// 60 fps.
fn frame_graph(ui: &mut Ui, state: &UiState) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(HISTORY as f32, 48.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, Color32::from_black_alpha(160));
    let y = |ms: f32| rect.bottom() - (ms / GRAPH_MAX_MS).min(1.0) * rect.height();
    let target = y(1000.0 / 60.0);
    painter.hline(
        rect.x_range(),
        target,
        Stroke::new(1.0, Color32::DARK_GREEN),
    );
    let points: Vec<Pos2> = (0..HISTORY)
        .map(|i| {
            let ms = state.frame_ms[(state.next_frame + i) % HISTORY];
            Pos2::new(rect.left() + i as f32, y(ms))
        })
        .collect();
    painter.line(points, Stroke::new(1.0, Color32::LIGHT_GRAY));
}

fn scene(ui: &mut Ui, state: &mut UiState, world: &mut World) {
    if state.selected.is_some_and(|e| !world.is_alive(e)) {
        state.selected = None;
    }
    egui::ScrollArea::vertical()
        .id_salt("tree")
        .max_height(220.0)
        .show(ui, |ui| {
            let roots: Vec<Entity> = world
                .entities()
                .filter(|&e| !world.has::<Parent>(e))
                .collect();
            for root in roots {
                tree_node(ui, world, root, &mut state.selected);
            }
        });

    ui.separator();
    match state.selected {
        Some(entity) => {
            ui.label(format!("{} {entity:?}", label(world, entity)));
            egui::ScrollArea::vertical()
                .id_salt("components")
                .show(ui, |ui| components(ui, world, entity));
        }
        None => {
            ui.label("Select an entity.");
        }
    }
}

fn label(world: &World, entity: Entity) -> String {
    match world.get::<Name>(entity) {
        Some(name) => name.as_str().to_owned(),
        None => format!("{entity:?}"),
    }
}

fn tree_node(ui: &mut Ui, world: &World, entity: Entity, selected: &mut Option<Entity>) {
    let text = label(world, entity);
    let children: Vec<Entity> = world
        .get::<Children>(entity)
        .map(|c| c.iter().copied().collect())
        .unwrap_or_default();
    let is_selected = *selected == Some(entity);
    if children.is_empty() {
        if ui.selectable_label(is_selected, text).clicked() {
            *selected = Some(entity);
        }
        return;
    }
    let id = ui.make_persistent_id(entity);
    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true)
        .show_header(ui, |ui| {
            if ui.selectable_label(is_selected, text).clicked() {
                *selected = Some(entity);
            }
        })
        .body(|ui| {
            for child in children {
                tree_node(ui, world, child, selected);
            }
        });
}

/// Components that must not be edited by hand: the hierarchy (change it
/// through `engine_scene` functions) and values derived every tick.
fn read_only(type_path: &str) -> bool {
    [
        Parent::type_path(),
        Children::type_path(),
        GlobalTransform::type_path(),
        PreviousGlobalTransform::type_path(),
    ]
    .contains(&type_path)
}

fn components(ui: &mut Ui, world: &mut World, entity: Entity) {
    let mut paths: Vec<&'static str> = world.components(entity).map(|(path, _)| path).collect();
    paths.sort_unstable_by_key(|path| short_name(path));
    for path in paths {
        egui::CollapsingHeader::new(short_name(path))
            .id_salt(path)
            .default_open(!read_only(path))
            .show(ui, |ui| {
                if let Some(value) = world.component_reflect_mut(entity, path) {
                    ui.add_enabled_ui(!read_only(path), |ui| {
                        edit::value(ui, value.as_partial_reflect_mut());
                    });
                }
            });
    }
}

/// `engine_scene::transform::Transform` -> `Transform`; generic arguments
/// keep their short names too.
fn short_name(type_path: &str) -> String {
    let mut out = String::new();
    for (i, part) in type_path.split(['<', '>', ',']).enumerate() {
        if i > 0 {
            // Re-insert the separator that ended the previous part.
            let at = type_path.match_indices(['<', '>', ',']).nth(i - 1);
            out.push_str(at.map_or("", |(_, s)| s));
        }
        let part = part.trim();
        out.push_str(part.rsplit("::").next().unwrap_or(part));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PerfInfo;
    use bevy_reflect::Reflect;
    use engine_core::Handle;
    use engine_core::math::{DVec3, Quat};
    use engine_scene::{Transform, insert_transform, set_parent};

    #[derive(TypePath)]
    struct Asset;

    #[derive(Reflect)]
    struct Everything {
        handle: Handle<Asset>,
        speed: f32,
        count: u32,
        enabled: bool,
        tags: Vec<String>,
        pair: (u8, f64),
        option: Option<f32>,
    }

    /// Runs the whole UI headless over a small scene with an entity
    /// selected, so every component type goes through the editor.
    #[test]
    fn panels_show_a_scene_and_its_components() {
        let mut world = World::new();
        let ship = world.spawn();
        world.insert(ship, Name::new("ship"));
        insert_transform(
            &mut world,
            ship,
            Transform::from_translation(DVec3::new(1.0, 2.0, 3.0))
                .with_rotation(Quat::from_rotation_z(0.3)),
        );
        let part = world.spawn();
        world.insert(part, Name::new("hull"));
        insert_transform(&mut world, part, Transform::IDENTITY);
        world.insert(part, PreviousGlobalTransform::default());
        world.insert(
            part,
            Everything {
                handle: Handle::from_raw(1, 2),
                speed: 1.5,
                count: 3,
                enabled: true,
                tags: vec!["a".into(), "b".into()],
                pair: (4, 5.0),
                option: Some(6.0),
            },
        );
        set_parent(&mut world, part, ship).unwrap();

        let ctx = Context::default();
        let mut state = UiState {
            selected: Some(part),
            frame_ms: vec![16.7; crate::HISTORY],
            next_frame: 0,
            ..UiState::default()
        };
        for _ in 0..2 {
            let mut requests = Requests::default();
            let mut input = InspectorInput {
                perf: PerfInfo::default(),
                gpu: "test gpu",
                render_paths: &["retro", "forward"],
                active_path: "retro",
                internal_resolution: (320, 180),
                memory: Some(MemorySnapshot::default()),
                process_memory: Some(engine_platform::memory::ProcessMemory {
                    working_set: 100 << 20,
                    committed: 200 << 20,
                }),
                worlds: vec![("sim", &mut world)],
                game_lines: &[("sea state", "Calm".to_owned())],
            };
            let output = ctx.run_ui(egui::RawInput::default(), |ui| {
                show(ui.ctx(), &mut state, &mut input, &mut requests);
            });
            assert!(!output.shapes.is_empty());
            output.drop_without_applying_deltas();
            assert_eq!(requests, Requests::default(), "nothing clicked");
        }
        // Showing never changes values.
        assert_eq!(world.get::<Everything>(part).unwrap().speed, 1.5);
        assert_eq!(state.selected, Some(part));
    }

    #[test]
    fn short_names_drop_module_paths() {
        assert_eq!(
            short_name("engine_scene::transform::Transform"),
            "Transform"
        );
        assert_eq!(
            short_name("engine_core::handle::Handle<engine_assets::mesh::Mesh>"),
            "Handle<Mesh>"
        );
        assert_eq!(short_name("f32"), "f32");
    }

    #[test]
    fn allocation_rates_cover_whole_seconds() {
        let mut state = UiState::default();
        let start = Instant::now();
        let mut snapshot = MemorySnapshot::default();
        update_alloc_rates(&mut state, &snapshot, start);

        snapshot.categories[Category::Sim as usize].allocations = 30;
        update_alloc_rates(
            &mut state,
            &snapshot,
            start + std::time::Duration::from_millis(500),
        );
        assert_eq!(
            state.alloc_rates,
            [0.0; Category::COUNT],
            "not a full second yet"
        );

        snapshot.categories[Category::Sim as usize].allocations = 120;
        update_alloc_rates(
            &mut state,
            &snapshot,
            start + std::time::Duration::from_secs(2),
        );
        assert_eq!(state.alloc_rates[Category::Sim as usize], 60.0);
        assert_eq!(state.alloc_rates[Category::Meshes as usize], 0.0);
    }

    #[test]
    fn hierarchy_and_derived_components_are_read_only() {
        assert!(read_only(Children::type_path()));
        assert!(read_only(GlobalTransform::type_path()));
        assert!(!read_only(engine_scene::Transform::type_path()));
        assert!(!read_only(Name::type_path()));
    }
}
