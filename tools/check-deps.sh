#!/usr/bin/env bash
# Enforces the dependency rules from CLAUDE.md and ENGINE_HANDOFF.md section 4:
#   - core, ecs, scene, assets, render-api, render-soft, light-bake, audio, and tcs-sim have no GPU, windowing, audio-device,
#     or platform dependencies (direct or transitive).
#   - tcs-sim depends on no engine crate except engine-core, engine-ecs, and
#     engine-scene (D-062).
#   - No engine crate depends on any game crate.
#   - The testbed depends on no TCS crate (it proves the engine is general).
# Run from the workspace root. Exits non-zero on the first violation report.
set -euo pipefail

# Crates (by name) that bring in GPU, windowing, input, or platform code.
PLATFORM_DEPS='^(winit|kira|cpal|alsa|alsa-sys|wgpu|wgpu-.*|naga|gilrs|gilrs-core|egui|egui-.*|eframe|glow|glutin|ash|metal|objc2|raw-window-handle|sdl2|engine-platform|engine-render-wgpu|engine-presentation|engine-inspector|engine-app)$'

PURE_CRATES=(engine-core engine-ecs engine-scene engine-assets engine-render-api engine-render-soft engine-light-bake engine-audio tcs-sim)
ENGINE_CRATES=(engine-core engine-platform engine-ecs engine-scene engine-assets
    engine-render-api engine-render-wgpu engine-render-soft engine-light-bake engine-audio engine-audio-kira
    engine-presentation engine-inspector engine-app)

failed=0

# Prints the unique names of every normal (non-dev, non-build) dependency of $1.
# Fails the script if `cargo tree` itself fails, so a typo can't pass silently.
deps_of() {
    local tree
    tree=$(cargo tree -p "$1" -e normal --all-features --prefix none --format '{p}') \
        || { echo "error: cargo tree failed for $1" >&2; exit 2; }
    echo "$tree" | sed -e 's/ .*//' | sort -u | grep -v -x "$1" || true
}

for crate in "${PURE_CRATES[@]}"; do
    deps=$(deps_of "$crate")
    bad=$(echo "$deps" | grep -E "$PLATFORM_DEPS" || true)
    if [[ -n "$bad" ]]; then
        echo "error: $crate must not depend on GPU/platform crates, but pulls in:"
        echo "$bad" | sed 's/^/    /'
        failed=1
    fi
done

deps=$(deps_of tcs-sim)
bad=$(echo "$deps" | grep -E '^engine-' | grep -v -E '^engine-(core|ecs|scene)$' || true)
if [[ -n "$bad" ]]; then
    echo "error: tcs-sim may depend only on engine-core, engine-ecs, and engine-scene, but pulls in:"
    echo "$bad" | sed 's/^/    /'
    failed=1
fi

for crate in "${ENGINE_CRATES[@]}"; do
    deps=$(deps_of "$crate")
    bad=$(echo "$deps" | grep -E '^tcs-' || true)
    if [[ -n "$bad" ]]; then
        echo "error: engine crate $crate must not depend on a game, but pulls in:"
        echo "$bad" | sed 's/^/    /'
        failed=1
    fi
done

deps=$(deps_of testbed)
bad=$(echo "$deps" | grep -E '^tcs-' || true)
if [[ -n "$bad" ]]; then
    echo "error: the testbed must not depend on TCS, but pulls in:"
    echo "$bad" | sed 's/^/    /'
    failed=1
fi

if [[ $failed -eq 0 ]]; then
    echo "dependency rules ok"
fi
exit $failed
