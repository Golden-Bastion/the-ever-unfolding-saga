# 3D Player Character Integration — Acceptance and Known Gaps

> Status: blocked / deferred from the v0.53.x release line. The production 3D renderer and current character prototype are preserved on `work/3d-player-character-rework`. This document records the observed failure and the acceptance contract for resuming the work; it does not claim that the current prototype satisfies it.

## Intended result

The imported 3D player character must replace the legacy player sprite as the visible player representation in the established spatial scene. It must not appear as a tiny secondary object beside the old character presentation.

The character must:
- Read clearly at the normal three-quarter gameplay camera framing, with a deliberate and consistent apparent height relative to doors, props, and other world objects.
- Preserve a credible human scale. Camera framing, model transforms, imported scene hierarchy, and asset units must be reconciled rather than compensating with arbitrary scale factors.
- Stay grounded and spatially aligned with the authoritative player position. It must not lag behind, drift, jump, snap, or appear to occupy a different position from the controlled character.
- Play a continuous, readable locomotion cycle while moving, with smooth transitions to and from idle. The animation must follow actual movement state and face the direction of travel consistently.
- Remain visually stable during starts, stops, direction changes, pauses, scene refreshes, and Android touch input.
- Remain presentation-only: it must not become an alternate authority for movement, collision, interaction reachability, or persisted gameplay state.

The existing three-quarter camera direction remains the target. Do not change camera framing merely to hide a model-scale or transform problem.

## Observed prototype failures

During owner playtesting on Android, the current character prototype:
- Appeared extremely small compared with other scene objects, including the door presentation.
- Moved or positioned inconsistently; the owner described its behavior as erratic and possibly laggy.
- Did not provide a sufficiently convincing, continuous walk presentation.
- Did not yet behave like a direct visual replacement for the legacy player character.

The owner does not currently identify the camera itself as the likely cause. The exact cause has not been established. Potential fault areas include imported GLB root/child transforms, model units and visual bounds, ground pivot, projection conversion, synchronization source, animation clip quality, locomotion-state detection, and facing/orientation. These are investigation targets, not confirmed diagnoses.

The attempted presentation alignment in v0.53.114 did not resolve the observed behavior and must not be treated as validated.

## Required investigation and acceptance

Before enabling the 3D player model as the normal player representation again:

1. Inspect the complete imported GLB scene hierarchy, node transforms, mesh bounds, armature, root motion, and animation clips. Record the actual model-space dimensions and ground-contact point.
2. Trace the player position from authoritative gameplay state through spatial presentation and the renderer. Establish one explicit coordinate conversion and one presentation transform; remove competing or stale position sources.
3. Verify facing direction and locomotion state transitions against actual player movement, including starts, stops, turns, pauses, and touch-controlled movement.
4. Calibrate visible height against grounded in-world references at the normal three-quarter camera view. Do not infer visual scale from source-file height alone.
5. Ensure the legacy sprite is hidden only when the 3D scene is loaded, positioned, and ready to render correctly. Avoid a tiny model replacing a correctly readable sprite.
6. Review the model and animation visually, then validate the integrated result on the owner's Android device. Automated checks cannot establish visual quality or movement feel.

Acceptance requires all of the following in one on-device playtest:
- The 3D model visibly replaces the legacy player sprite.
- Its apparent size is coherent with nearby world objects and remains readable without an arbitrary camera change.
- Its feet remain grounded and its position tracks the controlled character without visible lag, drift, or snapping.
- Walking is continuous and directionally coherent; idle/walk transitions are smooth.
- No regression is introduced to movement, collision, interactions, pause/menu input, or Android stability.

If the supplied model or its animations cannot meet these requirements, replace or reprocess the asset rather than weakening the acceptance criteria.

## Release boundary

The production 3D renderer, player GLB integration, character asset pipeline, and their follow-up fixes are deferred from v0.53.x. The pre-renderer release state is the commit immediately before PR #645: `160eb19fca981d4ce8ae6530259f887468644641`.

Continue this work from the preserved branch `work/3d-player-character-rework`. Do not reintroduce it into the release line until the acceptance criteria above are met and the owner has reviewed the Android result.
