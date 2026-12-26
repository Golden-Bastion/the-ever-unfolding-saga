# Presentation Direction

> This document defines the intended information hierarchy and interface composition. Shared artistic principles are defined in [Pixel-Art Visual Direction](pixel-art-direction.md); implementation status belongs in the root [roadmap](../../ROADMAP.md), and current screen behavior belongs in [system documentation](../systems/).

## Visual language and composition

The interface is a dark, restrained frame around an expressive, beautiful world. Use near-black and charcoal surfaces, fine borders, restrained warm brass/gold accents, compact iconography, and clear semantic colours for status. The existing onyx `#070707` remains the primary interface background token; it does not define the colour treatment of the game world.

The shared interface material direction is **Gothic stonework**: dark carved stone, weathered edges, aged bronze and subdued gold. Its character should be dignified and quietly monumental, suggesting the sacred through Gothic architecture and geometry without becoming religiously literal or detached from the grounded world. Use ornate medieval craftsmanship for major frames and panel corners, while keeping ordinary controls compact and legible. Ornament should establish hierarchy rather than fill every available space. Avoid bright, clean, cartoon-like UI treatments.

The world should remain the visual focus during spatial gameplay. Do not treat it as a background behind a permanent dashboard. Use silhouettes, layered depth, lighting, material distinction, and animation to keep people, threats, routes, and interactable objects readable. The interface should be legible and deliberate without competing with environmental composition.

The approved visual references apply to interface work as well as world art, but their influence is selective:

- **The Witcher 3:** contextual presentation, restrained information density, readable hierarchy, and the ability for interface elements to recede when they are not needed.
- **Kingdom Come: Deliverance:** practical clarity, believable object and equipment presentation, and interfaces that feel grounded rather than ornamental.
- **Dark Souls Remastered:** restraint, strong contrast, gothic atmosphere, and deliberate use of visual emphasis.

These references are not instructions to copy layouts, icons, typography, or exact visual treatments. Irondahl should use their principles to build a consistent interface of its own. Baldur's Gate II is not an approved visual reference for this project.

The following layouts describe intended information hierarchy, not a claim that every element already exists in the current build. Exact labels, numbers, icons, and key bindings may change as systems and usability tests mature.

## Exploration HUD

- Keep essential character status visible without covering the view: a portrait or clear character marker with health and other currently relevant vitals.
- Keep quest titles, objective lists, and progress in Character Hub → Quests rather than a persistent exploration-HUD panel. Let the player explicitly track one active quest there; if its next resolvable objective identifies a location, show that location's normal outlined name on the World Map. Do not add a separate quest marker. Keep contextual interaction prompts near the person, object, exit, or point of interest they refer to.
- Make local orientation and time context available with a compact compass/minimap and a readable time-of-day cue where useful.
- Keep secondary shortcuts compact and contextual. Avoid permanent panels for systems that are not relevant to the current activity.
- Use in-world markers and visual feedback to distinguish nearby opportunities from background scenery without turning every object into a labelled icon.
- Keep HUD contrast sufficient over bright snow, pale skies, water, foliage, firelight, and dark interiors. Use controlled backing surfaces or edge contrast where necessary instead of darkening the entire world to accommodate the HUD.

## Current v0.52.x baseline status

The current Character hub is accepted as representative and complete for the present scope. The existing desktop keyboard/mouse and Android touch/virtual-joystick arrangements for spatial exploration are also considered complete. These are stable baselines, not frozen designs: revisit them when a concrete gameplay feature or playtest finding demonstrates a need, rather than carrying routine polish as open work.

## Real-time combat HUD

- Preserve the spatial view and make combat state legible at a glance: target identity and health, player vitals, available abilities, and important resource/cooldown feedback.
- Communicate enemy attacks and dangerous areas through clear spatial telegraphs, not text alone.
- Show nearby allies and their current state when that information affects a decision. Offer a small set of plausible local commands and access to slow-motion tactical orders; do not present a remote army-command interface.
- Let the combat HUD add detail to the exploration HUD when needed, then recede when the encounter ends.
- Keep telegraphs and combat effects visually distinct from ordinary environmental light and decoration.

The current turn-based encounter interface is transitional and is not a target for significant visual investment. Defer bespoke enemy/boss health displays, combat-only HUD artwork, ability/cooldown presentation, and related assets until the real-time spatial combat replacement is developed. Player-status improvements in the exploration HUD remain useful independently and should avoid assumptions tied to the old encounter flow.

## Character hub, inventory, and equipment

- Treat the character screen as a navigable hub rather than one oversized panel. The current tabs are General, Reputation, Inventory, Quests, and Journal; future skills, relationships, work, followers, and legacy can become sections or tabs as their systems are implemented.
- Make identity and progression easy to scan: portrait, name/background, level or milestones, relevant attributes, conditions, and traits.
- Show equipped gear in relation to the character, with identifiable slots and an item grid or list that can be filtered by category. Communicate item properties and carrying limits where they matter.
- Keep equipment, inventory, skills, and records closely connected without forcing every detail onto the spatial HUD.
- Use the same grounded material language as the world for item and equipment art. Avoid decorative rarity treatments that obscure the item's actual form or make the interface visually noisy.

## World map, exploration map, and travel

The World Map is a geography-first atlas of the selected world or region. Generated terrain may remain visible beyond the character's knowledge, but location annotations are knowledge-gated: show only the outlined name of a visited, learned, or concretely quest-identified location at its real anchor. Fully unknown locations have no marker or label. Draw only physically discovered routes. Keep the current player position unmistakable and center the opening view on it.

A separate Exploration Map is derived from the same geography and applies the character's fog of war. It may be presented as a compact HUD minimap, an expanded navigation screen, or both. These presentations share the same exploration state and must not become independent geography sources.

The World Map supports orientation and geographical understanding; it is not a travel selector. There are no location cards, destination buttons, or fast-travel actions on the map. Physical route passages remain the current travel method. Any future skip-travel mechanic must be designed as a separate in-world system. The detailed data, knowledge, and presentation boundaries are defined in [World Map and Exploration Map](world-map-and-exploration-map.md).

## Shared feedback and mobile adaptation

- Reuse consistent visual patterns for buttons, status/resource bars, icons, item pickup and quest notifications, dialogue, and contextual messages. Use colour alongside iconography or text so meaning is not communicated by colour alone.
- Keep interaction states clear and consistent: default, hover, pressed, selected, disabled, and destructive actions must be distinguishable without relying on colour alone.
- Use animation to communicate transitions and state changes, not as decoration. Respect reduced visual space and avoid motion that delays interaction or obscures information.
- On Android, preserve the same gameplay priorities while reflowing and scaling the HUD for a smaller screen. Provide reachable touch controls for movement and primary actions, with larger contextual/combat controls placed where thumbs can comfortably reach them. The virtual joystick and action buttons should not obscure the character, nearby interactions, or important combat telegraphs.
- On desktop, keep keyboard/mouse guidance available where useful; the reference's WASD, interaction key, ability numbers, and character-menu key are examples, not immutable bindings. Controls should remain discoverable and remappable where supported.
- Adapt composition per platform rather than shrinking a desktop screenshot into a phone viewport. Maintain readable text, clear hit targets, and the ability to see the world while acting.
- Maintain equivalent information and gameplay capability across desktop and Android, while allowing layout and control placement to adapt to each platform.

## Spatial exploration vitals

Spatial exploration uses an 88-logical-pixel header with a 64-pixel primary row. The player-vitals panel stacks character name/level and the condition summary above a full-width 20-pixel health gauge whose blood fill communicates current health. The bar uses the shared health-gauge primitive with an explicit size, while the default gauge dimensions remain available to the transitional encounter screen. This is an exploration-status improvement, not an investment in the current combat interface; the planned enemy/boss HUD, minimap, and ally command controls remain future work.

## Boundaries

These are information-hierarchy and visual-direction goals, not a specification for the current screen layout or a claim that every listed control already exists. Current screen behavior is described in [system documentation](../systems/); future gameplay mechanics are described in their respective design specifications. The World Map's current knowledge, position, and presentation rules are documented in [World Map](../systems/world-map.md).


For generic outdoor surfaces without a fitting authored ground asset, prefer deterministic procedural ground artwork derived from biome, terrain, and world position over a flat colour fill. Preserve authored tile art where it is appropriate; procedural material is the fallback, not a replacement for authored content.
