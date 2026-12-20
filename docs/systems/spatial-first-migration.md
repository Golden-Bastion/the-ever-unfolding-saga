# Spatial-first function map

This document records the function audit of the former Gameplay dashboard and pause/navigation flow, and the final homes of those functions in the spatial-first experience. It records the function audit originally tracked under [#421](https://github.com/Golden-Bastion/the-ever-unfolding-saga/issues/421); the migration is complete.

**Status:** complete. The Gameplay dashboard renderer and route are retired. The pause menu and geography-backed World Map remain as spatial overlays; meditation, investigation, character records, Options, console, travel, and contextual interactions are available through their spatial or dedicated-screen entry points.

The placements below follow the project's established direction: keep frequent actions contextual, make deliberate activities convenient, and put detailed information and infrequent system operations in focused screens. They are architectural assignments, not approval of a specific button layout or visual design.

## Current spatial shell

The current spatial screen provides:

- No generic heading is shown during normal spatial play; the compact time-of-day indicator stands on its own. A location name appears only in a brief arrival notice on entry or travel.
- Character name, level, health, and active-condition summary.
- A status/message strip for movement and discovery feedback, with a temporary arrival notice for the current location.
- An Interact control that opens the player-anchored radial action wheel when eligible targets exist.
- A header menu button. Tapping opens the unified pause menu; holding it for 650 ms without dragging opens the developer console on touchscreens.
- Desktop movement through WASD/arrow keys and interaction through E/Confirm.
- Android movement through the virtual joystick and touch activation of the visible controls.

The existing desktop keyboard/arrow-key movement and Android virtual-joystick/touch control arrangements are accepted as complete for the current scope. Maintain the current behavior unless a concrete playtest finding or new gameplay feature requires a change.

Desktop Escape and Android system Back now open the existing unified pause menu over the spatial scene. Back while the menu is open dismisses it and resumes the same spatial session. The menu retains its existing Resume, Character, New Game, Load Game, Options, and Quit actions; its child screens continue returning to the paused spatial context. The former visible Leave control was removed during dashboard retirement; the corner menu button now opens pause and long-presses to console. While the menu is open, spatial movement, player animation, camera follow, and Android joystick input are paused.

The spatial screen already rebuilds its presentation after returning from a dedicated screen, using the retained local map and continuous character position. NavigationState now captures and restores the invoking screen. The header menu button replaces the old Gameplay dashboard menu button: tapping opens the unified pause menu, while a 650 ms touch hold without dragging opens the developer console. The desktop slash shortcut also remains available from spatial exploration.

## Function-to-surface assignment

| Existing function | Current owner and behavior | Proposed spatial home | Migration status |
|---|---|---|---|
| Current location and region | The former WorldView used LocationView to resolve the current location and its region from authoritative world data; the retired dashboard no longer builds that view. | Keep location names out of the persistent spatial header. Use the geography-backed World Map for current region/location context and discovered route connections. | Arrival announcement and the original graph-based World Map were implemented in v0.52.33; geography-backed surface presentation was added in v0.53.105. See [World Map](world-map.md). |
| Time and day/night | The former WorldView exposed day and 12 two-hour time portions; the spatial renderer now reads the authoritative world clock directly and owns the mod-aware sun/moon atlas. | Reuse the same sky phases in a compact horizon-and-celestial display with a 24-hour readout. Apply restrained warm dawn/dusk and cool night colour washes to the spatial environment, keeping the HUD above the wash. | Implemented in v0.52.30; both the environmental treatment and compact sky/clock are driven by authoritative world time. |
| Character vitals | The former dashboard rendered vitals; bevy_spatial.rs reads authoritative character data for the spatial vitals panel. | Keep the compact spatial vitals panel. Do not create a second HUD copy or independent values. | Present in spatial exploration. |
| Transient feedback and messages | bevy_feedback.rs presents level-up and quest-reward feedback and remembers the screen to which it should return. Spatial movement/discovery/arrival uses the spatial status message. | Keep short local feedback in the spatial status area; use the existing feedback overlay for consequential results and choices. | Existing mechanisms support the spatial context. |
| Travel to a connected local area | bevy_spatial.rs exposes physical passages as contextual targets and transitions through the existing world graph. | Keep physical passages in the world and discoverable through the interaction wheel. | Present in spatial exploration. |
| Fast travel to a known location | game::world_map derives previously visited destinations reachable through reciprocal connections between visited locations; game::actions::fast_travel_to applies the normal travel action per hop. | Select any eligible visited location directly on the World Map. Do not add a second destination-only Travel screen or persistent HUD control. | Available from the spatial World Map; each route hop advances time/turns and runs normal travel effects. Death, active threats, or consequential arrival events stop the journey at that location. |
| Enter spatial exploration | Lifecycle completion calls bevy_spatial::enter for the active character's location. | Enter the primary gameplay context directly after character creation, inheritance, or successful save loading; do not expose a separate Explore dashboard action. | Lifecycle completion enters spatial exploration directly. |
| Investigate an active threat | The former dashboard exposed Investigate only when the authoritative threat state allowed it; the spatial contextual action now uses bevy_combat::begin and opens the existing Combat screen. | Show an Investigate control beside Interact only while an active threat belongs to the current location. Continue to call the authoritative combat entry point; do not invent a separate investigation/combat ruleset or a spatial threat actor solely to host a button. | Available beside Interact while an eligible threat is active. |
| Meditate | bevy_records.rs owns the Meditation screen and checks the authoritative safe-to-meditate rule and available targets. | Offer Meditate in the spatial pause menu only while the authoritative safe-to-meditate check passes. Open the existing dedicated screen and return to the same paused spatial context. | Available through the spatial pause menu when safe. |
| Character records | bevy_records.rs owns the Character hub and its General, Reputation, Inventory, Quests, and Journal tabs. | Open the existing Character hub as a dedicated screen from the spatial pause menu. Its Back action returns to the same paused spatial scene. Do not split Inventory, Quests, or Journal into unrelated permanent HUD panels. | Available through the spatial pause menu; regression tests cover all five tabs and nested detail/journal back paths retaining the spatial parent. |
| Talk, search remains, examine, and enter passages | bevy_spatial.rs and interaction_actions.rs discover eligible nearby action/target pairs; the radial wheel presents them. bevy_interactions.rs handles dialogue and remains overlays. | Keep these as proximity- and eligibility-driven contextual actions. They should not return as detached dashboard buttons. | Present in spatial exploration. |
| Options | bevy_options.rs owns the Mods and Interface tabs. The screen returns to the screen that opened it. | Open the existing Options screen from the spatial pause menu. Keep mod management and interface preferences in the dedicated screen. | Available through the spatial pause menu. |
| Resume, New Game, Load Game, Quit | The spatial pause-menu state owns these actions. New/load/quit continue through the lifecycle flows. | Reuse the existing pause menu as an overlay over spatial play. Resume or Back returns to the same spatial session; the other actions retain their existing lifecycle behavior. | Available from the spatial header menu button, desktop Escape, and Android Back. |
| Developer console | bevy_console.rs owns the console and command input; the existing menu-button gesture distinguishes a tap from a 650 ms touch hold. | Keep developer access separate from the player-facing system menu. Expose it through the spatial header menu button's long-press and retain the desktop slash shortcut. | Implemented: tap opens pause; a 650 ms touch hold without dragging opens the console; closing it restores the spatial session. |
| Legacy Gameplay dashboard | The transitional dashboard previously hosted world context, detached actions, and navigation. | Retire the dashboard renderer and navigation destination; retain only the pause/navigation overlay and geography-backed World Map in the spatial scene. Dedicated screens return to spatial exploration. | Complete: dashboard renderer, route, and Leave transition removed. |

## Authoritative behavior that must remain unchanged

The spatial interface must route into existing gameplay behavior rather than reproduce it:

- Fast travel uses only previously visited locations and reciprocal paths made from visited locations, applying the existing travel action per hop. Physical passages remain the ordinary travel method in spatial gameplay.
- Meditation continues to enforce the safe-location and target rules in the action layer.
- Investigation continues to begin through the existing combat adapter and authoritative combat system.
- Character records continue to use the existing Character hub and tab/detail navigation.
- Save loading, import, export, and deletion remain owned by the lifecycle Load screen. Options owns mod management and interface preferences.
- New Game, Load Game, and Quit continue through lifecycle state transitions.
- NPC dialogue, remains recovery, points of interest, and passage eligibility continue to use the existing spatial interaction discovery and interaction systems.
- World time, quests, history, reputation, and persistence remain authoritative in the game state. The spatial presentation does not create parallel copies of these values.

## Recommended implementation order

1. **Spatial system-menu access (implemented in v0.52.26).** Escape/Android Back opens the existing pause menu over the spatial scene; Back dismisses it to the same map and player position. The separate Leave route has since been removed with the dashboard.
2. **Travel entry (superseded by map fast travel in v0.52.33).** The original spatial pause-menu destination selector has been removed. The World Map now allows fast travel to previously visited places through visited reciprocal routes; every hop uses the existing travel action. Back returns to the pause menu. Unvisited places must be reached through spatial movement and physical passages.
3. **Meditation entry (implemented in v0.52.28).** The spatial pause menu shows Meditate only when the authoritative safe-to-meditate check passes; the existing screen and target rules remain unchanged.
4. **Character entry (verified in v0.52.31).** Keep the Character hub and all nested inventory, quest, chronicle, and journal flows attached to their spatial invoking context; regression tests cover every top-level tab and nested Back path.
5. **Threat/investigation presentation (implemented in v0.52.29).** Show Investigate beside Interact only while an active threat belongs to the current location; start the existing Combat flow through `bevy_combat::begin`.
6. **Time and day/night presentation (implemented in v0.52.30).** Reuse the existing 12-part world clock and sun/moon atlas for a compact spatial sky display and 24-hour readout. Apply a subtle environment-wide dawn/dusk/night colour wash beneath the HUD; keep this presentation owned by the spatial scene; the old dashboard sky renderer has been removed.
7. **Lifecycle hand-off (implemented in v0.52.31).** New character creation, inheritance, and successful save loading enter spatial exploration directly. The explicit Leave route is retired with the dashboard; campaign returns now use lifecycle transitions.
8. **Region and location context (interim map and fast travel implemented in v0.52.33).** Announce the current location briefly on entry or travel rather than displaying its name permanently. The focused World Map shows the current region and location, explored places, and immediate frontier exits. Previously visited locations reachable through explored reciprocal routes can be fast-traveled to directly from map nodes. Each hop uses the normal travel action and stops at danger or consequential arrival events. Unvisited places remain accessible through ordinary spatial gameplay and physical passages. The geography-backed surface map uses persisted anchors, discovered route geometry, and bounded broad-terrain summaries from surveyed visible regions; the graph layout remains a fallback when visible anchors are incomplete. See [World Map](world-map.md). Do not add a permanent region panel to the spatial HUD.
9. **Retirement review (complete).** The dashboard renderer, `ScreenId::Gameplay`, and transition-only Leave path have been removed. The pause menu and geography-backed World Map remain hosted by spatial exploration.

## Status and related work

The dashboard retirement and spatial-first function migration are complete. The former Gameplay renderer and navigation route are removed; the pause menu, geography-backed World Map, contextual actions, focused record screens, Options, and developer tools retain their current owners and entry points.

The project owner has confirmed that integrated desktop/Android validation of the migrated flow (#421) and separate manual visual/interaction validation of the spatial renderer, Old Shrine chamber, and directional animation (#446) are complete. Both issues are closed. Their issue threads do not contain detailed per-case result logs, so this records owner-confirmed completion rather than claiming that automated tests cover the manual checks. Other future spatial-topology and presentation work is tracked in the root [roadmap](../../ROADMAP.md).
