//! Editing any reflected value: numbers, booleans, strings, and glam vectors
//! and rotations get widgets; structs, tuples, and lists recurse; anything
//! else is shown as text.

use bevy_reflect::{PartialReflect, ReflectMut};
use egui::{DragValue, Ui};
use engine_core::math::{DVec3, EulerRot, Quat, Vec2, Vec3};
use engine_ecs::Entity;

/// List and array elements shown before "... and N more".
const MAX_ELEMENTS: usize = 32;

/// Draws an editor for `value`. Returns `true` if it changed.
pub(crate) fn value(ui: &mut Ui, value: &mut dyn PartialReflect) -> bool {
    if let Some(changed) = leaf(ui, value) {
        return changed;
    }
    let mut changed = false;
    match value.reflect_mut() {
        ReflectMut::Struct(s) => {
            for i in 0..s.field_len() {
                let name = s.name_at(i).unwrap_or("?").to_owned();
                if let Some(field) = s.field_at_mut(i) {
                    changed |= field_row(ui, i, &name, field);
                }
            }
        }
        ReflectMut::TupleStruct(t) => {
            // A newtype (`Name(String)`) shows its one field directly.
            if t.field_len() == 1 {
                if let Some(field) = t.field_mut(0) {
                    changed |= self::value(ui, field);
                }
            } else {
                for i in 0..t.field_len() {
                    if let Some(field) = t.field_mut(i) {
                        changed |= field_row(ui, i, &i.to_string(), field);
                    }
                }
            }
        }
        ReflectMut::Tuple(t) => {
            for i in 0..t.field_len() {
                if let Some(field) = t.field_mut(i) {
                    changed |= field_row(ui, i, &i.to_string(), field);
                }
            }
        }
        ReflectMut::List(list) => {
            let len = list.len();
            for i in 0..len.min(MAX_ELEMENTS) {
                if let Some(item) = list.get_mut(i) {
                    changed |= field_row(ui, i, &format!("[{i}]"), item);
                }
            }
            more(ui, len);
        }
        ReflectMut::Array(array) => {
            let len = array.len();
            for i in 0..len.min(MAX_ELEMENTS) {
                if let Some(item) = array.get_mut(i) {
                    changed |= field_row(ui, i, &format!("[{i}]"), item);
                }
            }
            more(ui, len);
        }
        ReflectMut::Enum(e) => {
            ui.label(e.variant_name());
        }
        _ => {
            ui.label(format!("{value:?}"));
        }
    }
    changed
}

/// One labeled field: small values on one line, nested ones indented below.
fn field_row(ui: &mut Ui, index: usize, name: &str, field: &mut dyn PartialReflect) -> bool {
    ui.push_id(index, |ui| {
        if is_leaf(field) {
            ui.horizontal(|ui| {
                ui.label(name);
                self::value(ui, field)
            })
            .inner
        } else {
            egui::CollapsingHeader::new(name)
                .default_open(true)
                .show(ui, |ui| self::value(ui, field))
                .body_returned
                .unwrap_or(false)
        }
    })
    .inner
}

fn more(ui: &mut Ui, len: usize) {
    if len > MAX_ELEMENTS {
        ui.label(format!("... and {} more", len - MAX_ELEMENTS));
    } else if len == 0 {
        ui.label("(empty)");
    }
}

/// Whether [`leaf`] draws `value` as a single-line widget.
fn is_leaf(value: &dyn PartialReflect) -> bool {
    macro_rules! any_of {
        ($($t:ty),*) => { $(value.try_downcast_ref::<$t>().is_some())||* };
    }
    any_of!(
        f32, f64, i8, i16, i32, i64, isize, u8, u16, u32, u64, usize, bool, String, Vec2, Vec3,
        DVec3, Quat, Entity
    ) || matches!(
        value.reflect_ref(),
        bevy_reflect::ReflectRef::Opaque(_) | bevy_reflect::ReflectRef::Enum(_)
    )
}

/// Widgets for the common leaf types. `None` if `value` isn't one.
fn leaf(ui: &mut Ui, value: &mut dyn PartialReflect) -> Option<bool> {
    macro_rules! numbers {
        ($($t:ty),*) => {$(
            if let Some(x) = value.try_downcast_mut::<$t>() {
                return Some(ui.add(DragValue::new(x).speed(1.0)).changed());
            }
        )*};
    }
    if let Some(x) = value.try_downcast_mut::<f32>() {
        return Some(ui.add(DragValue::new(x).speed(0.01)).changed());
    }
    if let Some(x) = value.try_downcast_mut::<f64>() {
        return Some(ui.add(DragValue::new(x).speed(0.01)).changed());
    }
    numbers!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);
    if let Some(b) = value.try_downcast_mut::<bool>() {
        return Some(ui.checkbox(b, "").changed());
    }
    if let Some(s) = value.try_downcast_mut::<String>() {
        return Some(ui.text_edit_singleline(s).changed());
    }
    if let Some(v) = value.try_downcast_mut::<Vec2>() {
        return Some(drags(ui, &mut [&mut v.x, &mut v.y]));
    }
    if let Some(v) = value.try_downcast_mut::<Vec3>() {
        return Some(drags(ui, &mut [&mut v.x, &mut v.y, &mut v.z]));
    }
    if let Some(v) = value.try_downcast_mut::<DVec3>() {
        let changed = ui.add(DragValue::new(&mut v.x).speed(0.05)).changed()
            | ui.add(DragValue::new(&mut v.y).speed(0.05)).changed()
            | ui.add(DragValue::new(&mut v.z).speed(0.05)).changed();
        return Some(changed);
    }
    if let Some(q) = value.try_downcast_mut::<Quat>() {
        return Some(rotation(ui, q));
    }
    if let Some(e) = value.try_downcast_ref::<Entity>() {
        ui.label(format!("{e:?}"));
        return Some(false);
    }
    match value.reflect_ref() {
        bevy_reflect::ReflectRef::Opaque(_) => {
            ui.label(format!("{value:?}"));
            Some(false)
        }
        _ => None,
    }
}

fn drags(ui: &mut Ui, values: &mut [&mut f32]) -> bool {
    let mut changed = false;
    for v in values {
        changed |= ui.add(DragValue::new(*v).speed(0.01)).changed();
    }
    changed
}

/// A rotation edited as yaw, pitch, roll in degrees (Y, then X, then Z).
fn rotation(ui: &mut Ui, q: &mut Quat) -> bool {
    let (y, x, z) = q.to_euler(EulerRot::YXZ);
    let mut angles = [y.to_degrees(), x.to_degrees(), z.to_degrees()];
    let mut changed = false;
    for (angle, name) in angles.iter_mut().zip(["yaw", "pitch", "roll"]) {
        changed |= ui
            .add(
                DragValue::new(angle)
                    .speed(0.5)
                    .prefix(format!("{name} "))
                    .suffix("°"),
            )
            .changed();
    }
    if changed {
        let [y, x, z] = angles.map(f32::to_radians);
        *q = Quat::from_euler(EulerRot::YXZ, y, x, z).normalize();
    }
    changed
}
