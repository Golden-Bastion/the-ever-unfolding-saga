# Persistent local encounters

## Purpose

A spatial encounter is a persistent, map-owned hostile actor created from a campaign encounter profile. The encounter record remains authoritative after materialization: movement, health, awareness, and lifecycle status are not regenerated when the player re-enters the location or when campaign/mod content changes.

This system adds a deliberately small local movement and perception layer to those existing records. It is not the general NPC decision-making architecture described in [NPC behaviour](../design/npc-behavior.md), and it does not replace the existing turn-based combat system.

## Authored behaviour

An encounter profile may omit `behaviour`, or provide a configuration such as:

```json
{
  "behaviour": {
    "movement": "roaming",
    "detection_range": 8,
    "roaming_radius": 6,
    "action_interval_minutes": 3
  }
}
```

`movement` is either `stationary` or `roaming`. Omitted behaviour defaults to stationary, which preserves existing campaigns and older mod content. Detection range and roaming radius are measured in local grid tiles using Manhattan distance; the roaming radius is a leash around the encounter's actual spawn position. Decision intervals use authoritative in-game minutes.

The profile is snapshotted when the encounter is first materialized. An update to campaign content does not retroactively change an existing actor. A mod override that omits behaviour preserves the base profile's authored setting; a mod may explicitly replace it.

## Local decision loop

Only active encounters with the roaming movement profile participate. The local simulation runs when the active spatial exploration clock advances, not once per render frame. Each due actor makes at most one decision per update. Its next deadline is scheduled from the current world time, so elapsed time spent outside the local map does not trigger catch-up bursts.

When unaware, an actor deterministically chooses a valid adjacent tile inside its home leash. Movement is cardinal and rejects impassable terrain, blocking props, the entry tile, exits, points of interest, interactables, other encounters, and closed or locked door edges.

An actor within its configured detection range can see the player through the shared door-aware local line-of-sight rules. Detection records the player's current tile and changes awareness to `pursuing`. The actor uses breadth-first local pathfinding to take one step toward that last-known tile per decision. It stops adjacent to the player and never occupies the player's tile.

When line of sight is lost, awareness changes to `searching`. The actor continues toward its last-known position, then returns to `unaware` after reaching an adjacent tile or finding no valid path. If the player is seen again, the actor resumes pursuit and refreshes the remembered position. Pursuit and searching may carry an actor beyond its original home leash; after forgetting the player, it uses local pathfinding to return to a valid tile inside that leash before ordinary roaming resumes. A temporarily blocked return path is retried on later decision intervals.

## Lifecycle and deferred updates

Defeat is terminal by default. A defeated encounter record remains in its local map, retains its identity and spawn-group reservation, and is never revived, healed, rerolled, or replaced merely because time passes, the map is re-entered, or campaign/mod content changes. This keeps cleared threats cleared and avoids an implicit farming loop.

A later threat is a new authored world event, not a respawn of the old record. It must use a separately eligible spawn group or another explicit encounter-creation event, producing a new persistent identity while leaving defeated records intact. There is no automatic timed respawn or replenishment policy in this system.

Materialized inactive areas continue low-fidelity local roaming while the world clock advances. A deterministic rotating scheduler selects at most eight inactive areas per world minute; each selected area processes at most 32 due encounter decisions in stable, rotating actor-ID order. An unloaded actor cannot see the player, but retains its last-known area and tile. If a roaming encounter can see the player cross an authored `SpatialAreaConnection`, it records the destination endpoint and may pursue through the directed area graph. It walks to each passage using local pathfinding, transfers only when adjacent to the endpoint, and arrives on the nearest unoccupied walkable tile beside the destination endpoint. The route is selected deterministically across currently materialized areas belonging to the same location. If the actor loses the trail, it searches locally and then returns through available connections to its original home area. Each actor receives at most one decision per simulation update, and its next deadline is scheduled from current world time; missed movements are not replayed in bursts. Background simulation does not materialize unvisited blueprints. Cross-location/region-scale travel and general NPC movement remain outside this encounter-specific system.

## Persistence and compatibility

The existing `SpatialEncounter` record stores the behaviour snapshot, original home area and tile, awareness state, last-known player area and tile, next decision time, and current position. Area transfers move the same encounter record between persistent `SpatialAreaState` collections without changing its stable ID, health, profile snapshot, or schedule. These fields are serialized in the owning `SpatialAreaState` and copied back to authoritative world persistence as the local or cross-area simulation changes. Defeated status and spawn-group reservation are persisted with the same record.

Older encounter records deserialize with stationary behaviour and unaware state. Missing home/last-known positions and area IDs default to unset; the first area simulation establishes the current area as the home area. The next action deadline defaults to zero. Older local maps that omit encounter records remain valid.

## Current boundaries

This implementation is intentionally local and bounded:

- No cross-location or region-scale roaming.
- No automatic respawning or replenishment; new encounters require an explicitly eligible authored group or encounter event.
- No simulation in unmaterialized blueprints or arbitrary background regions; only materialized areas participate in the bounded world-time scheduler.
- No general-purpose aftermath, corpse-decay, or detached-part lifecycle.
- No generic NPC personality, social knowledge, group coordination, orders, or reactions by unrelated actors.
- No autonomous real-time combat. Encounter engagement and resolution continue through the existing turn-based system.

These are separate future systems, not prerequisites for continuing functional development. Placeholder presentation remains sufficient; authored encounter or character artwork is not required by this contract.
