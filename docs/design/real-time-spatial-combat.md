# Real-Time Spatial Combat

> Design record migrated from [GitHub issue #252](https://github.com/Golden-Bastion/the-ever-unfolding-saga/issues/252). This document preserves the settled direction and constraints. Implementation status and sequencing belong in the root [roadmap](../../ROADMAP.md); this document is not a progress log.

This is the settled design contract for the real-time spatial combat replacement path. It records the agreed player-facing rules, simulation boundaries, and implementation sequence. Exact balance values and content breadth remain implementation-time tuning decisions; they must not be used to defer foundational architecture.

## Goal

Design a real-time, top-down 2D combat system built around player decisions and timing rather than manual pixel-perfect movement.

The player should control movement, attack style, attack timing, defense, target decisions, and combo execution. The combat system should provide restrained close-range positioning assistance and coherent combat choreography without taking over movement or pursuit.

The system must preserve the game's RPG/stat foundations and remain compatible with the existing authoritative gameplay model.

## Core combat model

- Hostility begins a real-time encounter immediately; the simulation never pauses or slows to announce combat.
- An encounter can be active before either side lands a hit. A hostile noticing, targeting, approaching, or preparing to attack the player is sufficient to establish the developing encounter.
- The player retains direct movement control throughout combat and can deliberately reposition, pursue, or retreat.
- Assisted positioning supplies only small local corrections for close-range alignment and readable attack choreography. It is not an automatic movement or pursuit controller.
- The fight is a continuous exchange rather than a turn sequence, with meaningful agency through movement, attack style and timing, defense, target decisions, and combo continuation.
- Combat uses the existing authoritative character, health, condition, equipment, and persistence systems rather than introducing parallel versions of them.

## Assisted positioning and combat movement

The player remains free to move at all times during combat. Deliberate movement input always takes priority. When the player has remained stationary briefly, the system may make small positional corrections so that close-range contact and animation read plausibly. These corrections should be local and restrained; they must not move the player several metres, carry them around a room, or override deliberate movement.

Assisted movement must remain inside physically reachable space and respect authoritative terrain, collision footprints, props, walls, doors, and other movement constraints. It may choose a convenient short path within reachable space, but must not pass through obstacles, teleport, or exploit geometry. It must not close meaningful distance to a target or automatically chase a moving target. If an enemy moves beyond immediate attack reach, the player must move to follow. Fast/Strong/Group attack definitions may include their own bounded, collision-respecting action displacement.

The purpose is to improve close-range choreography, not to remove spatial agency. Movement remains a valid way to disengage or retreat.

## Initial attack styles

The first weapon is a sword, with three attack styles:

### Strong

- Slower, committed attack.
- Usually a directional slash or thrust.
- Higher damage/impact than Fast.
- Intended to be useful against tougher opponents, openings, or defensive states.
- Higher commitment and therefore greater risk when mistimed.

### Fast

- Faster and weaker than Strong.
- Slash or thrust that also changes the PC's position.
- Used as a hit-and-run / repositioning attack.
- Should support maintaining combat tempo and chaining into further actions.

### Group

- Arcing slash aimed toward a group of targets.
- Moderate/specialized rather than simply a midpoint between Strong and Fast.
- Intended to threaten multiple nearby enemies.
- Can be inefficient against some single tough targets and poor against situations where its arc/timing is unfavorable.
- Particularly valuable against swarms of weaker enemies.

The three styles should have distinct timing, movement, animation, hit coverage, risk, and combo behavior.

## Timing and combos

- Attacks should have synchronized startup, active/hit, and recovery phases.
- Each attack should provide a timing window for continuing a combo.
- The UI should visibly and/or audibly hint at the appropriate moment to press/click.
- Desktop input should support mouse left-click for attacking.
- Android should use three touch buttons, one for each attack style.
- Better timing should produce better combat outcomes and presentation.
- Higher combos (roughly 3–4+ as an initial design direction) may increase damage and/or unlock stronger effects, animations, music layers, and severity.
- Flawless/precise execution should provide an incentive to play skillfully instead of repeatedly using the safest basic attack.
- High-level combo execution should be rewarding without becoming mandatory for basic survivability.

## Defense

Defense is one semantic action shared across platforms. Desktop invokes it through a keyboard binding; Android exposes a visible on-screen defense button. Exact key binding and final touch placement are implementation details, not separate gameplay rules.

Timing determines the outcome:

- A broad valid window produces a block that reduces incoming damage.
- A narrow parry window around the moment of impact can negate the hit and create an opening.
- Outside the valid timing windows, the player is exposed and normal hit resolution applies.

Enemy telegraphs must communicate attack timing through readable behaviour and presentation. Defense remains an active decision, not a permanent passive damage reduction.

## Threat awareness, encounter lifecycle, and disengagement

Combat is real-time from the moment hostility begins. There is no time slowdown, pause, or separate warning phase. Hostile intent and immediate danger are distinct, however: enemies may notice, identify, target, approach, or prepare before they are close enough to attack. The player can use this developing threat window to engage, move away, prepare a defense, or choose another response. The world continues running throughout.

Communicate threat through diegetic cues first: posture, facing, movement, sounds, coordination, and other observable behaviour. Subtle HUD indicators are also acceptable when they materially improve clarity, but must not clutter the screen or issue explicit step-by-step commands. Cues should convey relevant facts such as awareness, hostile intent, effective range, danger, or a visible opening without taking control from the player.

An encounter can end when the player escapes or all hostiles are defeated, but disengagement does not reset the world or erase what enemies know. Post-encounter behaviour depends on the individual enemy and circumstances. Guards or soldiers may investigate, search, raise an alarm, call for help, or pursue. Defensive creatures may return to their home or territory. Predators may continue stalking or hunting. Enemies may also abandon the search when their motives, capabilities, or circumstances justify it.

Recognition and memory depend on cognitive capability. Intelligent characters may recognize the player and remember appearance, previous encounters, and relevant actions. Less intelligent creatures may retain only basic threat associations or instinctive responses. Distinguish an actor's ability to recognize, remember, and interpret what happened; do not grant every enemy human-like identity memory or perfect knowledge.

## Enemy encounters and AI

Encounter composition should not be hard-coded to a single fixed enemy count.

Support, as appropriate:

- lone enemies;
- small groups of roughly 2–3 stronger enemies;
- swarms of weak enemies;
- enemies that enter or emerge during an encounter;
- bosses or other unique major encounters.

The practical simultaneous-entity limits should be driven by gameplay readability, presentation, and Android performance rather than an arbitrary universal cap.

Enemy behavior should be designed around readable combat roles and varied attack/defense rhythms so encounters can be difficult without simply scaling HP/damage. Combatants should reuse the shared [NPC behaviour specification](npc-behavior.md) for personality, capabilities, perception, knowledge, reaction limits, and relevant memory rather than introducing a separate personality system for combat.

Combat role and personality are independent. Two enemies with the same role may differ in courage, aggression, caution, patience, discipline, or willingness to cooperate. Competence, equipment, injuries, morale, orders, immediate danger, and available information also affect their choices. These characteristics should influence concrete tactics and risk tolerance, not merely dialogue or cosmetic labels.

Enemies should not automatically know the player's exact position or intentions when they cannot perceive or infer them. Awareness should reflect sight, sound, recent contact, communication, and other plausible evidence. Reactions should allow for attention and reaction delays; mistakes, hesitation, retreat, surrender, or regrouping may be appropriate where supported by the character and encounter.

Group behaviour may include protecting allies, coordinating approaches, exploiting openings, maintaining distance, flanking, or withdrawing. Coordination depends on communication, shared knowledge, leadership, and circumstances; enemies should not act with perfect collective awareness by default.

Potential role families include aggressive, defensive, skirmishing, swarm-oriented, heavy, and boss behaviors, but these are design directions rather than a fixed implementation requirement. Morale and willingness to continue fighting should be distinct from health: injury, fear, leadership, loyalty, objectives, and escape options can influence whether a combatant continues, retreats, or surrenders.

## Hit, damage, and injury model

Combat resolves hits automatically from real-time action; the player does not select individual body regions or aim at anatomical hit zones. Hit location is determined automatically from the actual circumstances of contact, including attack direction and trajectory, relative position and movement, defender orientation, weapon characteristics, attack style, and defensive outcome. Where contact does not clearly determine a region, bounded variation may leave the outcome to chance. The player never selects or aims at a body part. Body-region inference belongs to authoritative simulation logic and does not require a separate physical hitbox for every body part.

The system must represent at least head, torso, arms, and legs as distinct injury regions from its first foundational implementation. A structured hit result records the affected region and severity. Severity progresses from none through ordinary, serious, severe, and catastrophic outcomes. Not every successful hit causes an injury; injury resolution considers the attack, contact, protection, defense, and relevant character capabilities.

Health damage and injuries are related but distinct consequences. Combat extends the existing health and condition systems rather than introducing a parallel combat-only health model. Injuries have direct mechanical consequences from the beginning: head injuries may impair perception or concentration; torso injuries may reduce endurance or physical performance; arm injuries may impair attacks, handling, or carrying; leg injuries may impair movement, balance, and mobility. Severity determines the scale of the consequence, and multiple injuries may compound according to explicit rules.

Injuries persist beyond the encounter. Recovery combines natural healing over time with treatment. Minor injuries may heal with rest and time; serious injuries take longer and benefit from treatment; severe injuries may require appropriate care to avoid complications or lasting consequences. Treatment improves recovery but does not instantly erase an injury. The initial injury catalogue may be small, but the anatomical model, resolution, persistence, consequence, and recovery interfaces must be extensible and functional before the first playable encounter is considered complete.

## Armour, equipment, and displayed appearance

Armour protection is regional and follows the actual coverage of equipped items. A helmet protects the head; a breastplate protects the torso; arm and leg protection applies only where the item covers those regions. Layered clothing, padding, and armour may contribute different protective properties. Armour is not one universal defensive value applied equally to the whole character.

Mechanical equipment and displayed appearance are separate. The player may display an acquired outfit or item appearance while retaining the protection and other mechanical properties of the actually equipped items. Cosmetic appearance does not alter combat calculations. Initially, displayed appearances are limited to outfits and items the character has acquired; a broader independent wardrobe is a possible distant-future feature, not a current requirement.

The system should avoid requiring a unique visual asset for every armour/equipment combination. Prefer reusable and composable appearance assets, sensible layer reuse, and restrained asset requirements. Heavy armour may impose plausible trade-offs such as mobility, stamina, or noise costs, but effective defence must not require the character to sacrifice their preferred appearance or be visually buried under plate. Knightly armour remains a supported aesthetic and equipment choice, not a mandatory optimal build.

## Defeat, incapacitation, and death

Reaching zero health initiates defeat resolution; it does not unconditionally force death. Death remains the default outcome for both player characters and enemies. Non-lethal outcomes—such as incapacitation, unconsciousness, capture, or surrender—are special cases supported when the attacker, character, encounter, and surrounding circumstances justify them. These outcomes share the same defeat framework rather than being separate player-only or enemy-only systems. Existing death, character-life, inheritance, and persistence rules remain authoritative.

## Combat presentation

Combat events should be structured so presentation is driven by gameplay results rather than by text strings. Presentation should communicate the state of the fight through animation and world cues, with restrained HUD support for threat awareness, range, timing, defense opportunities, and relevant combat feedback. HUD indicators supplement observable behaviour; they must not become a crowded instruction feed.

The foundational event model should support concepts such as:

- AttackStarted
- AttackConnected
- DamageTaken
- Blocked
- Parried
- HeavyHit
- PlayerWounded
- CatastrophicInjury
- EnemyDefeated

The presentation layer can then react with animation, movement, sound, music, blood, screen effects, and textual feedback while the simulation remains authoritative.

## Blood and injury effects

### Ground blood

- Blood should appear in world space around impacts.
- Blood can accumulate during an encounter.
- An area may eventually become heavily stained without requiring unlimited new layers.
- Blood remains in the location for several in-game days after combat.
- It should then dry, fade, or otherwise decay according to world/platform rules.
- The system should avoid unbounded per-impact visual entities and should support pooling, aggregation, saturation, or other scalable approaches.

### Screen blood

- Hits on the PC can produce temporary screen-space blood/splatter.
- The screen should progressively gain a bloody/red edge effect as the PC's injury worsens.
- Individual hits may temporarily intensify the effect.
- Persistent screen effects should represent the PC's current injury state rather than merely the fact that any hit occurred.

### Severe injuries and gore

- Ordinary hits should have restrained feedback.
- Higher-severity hits should produce stronger reactions and presentation.
- Extreme attacks may visually depict severe wounds, ripping apart, dismemberment, or other catastrophic outcomes.
- These effects should be grounded in an underlying severity/injury result instead of being independent cosmetic logic.

## Corpses and aftermath

Defeated enemies should leave persistent environmental consequences.

- Corpses should remain in the location for several in-game days.
- Later world simulation/presentation may imply them being eaten by animals, looted, removed, or otherwise disturbed.
- Not every aftermath step needs to be literally simulated; some can be represented as visual state changes or later events.
- Corpses and blood should therefore be treated as part of short-lived world state rather than effects that disappear when the encounter UI closes.

## Music/audio integration

The combat system should expose enough structured state/events for the future audio system (#230) to react to combat quality and intensity.

Examples include:

- entering combat;
- escalating combat intensity;
- successful combo continuation;
- high/flawless combo states;
- heavy/severe hits;
- victory;
- defeat.

Combo progression may layer or otherwise intensify combat music.

The combat implementation should not directly own audio-file management.

## Platform considerations

### Desktop

- Mouse left-click attacks.
- Keyboard/other existing semantic input remains available for navigation and other actions.

### Android

- Landscape presentation.
- Three persistent/clear touch attack controls for Strong, Fast, and Group.
- Timing should be readable on touchscreens.
- Visual effects, particles, persistent blood, corpses, and entity counts should have platform-aware presentation budgets.
- Android may use faster visual decay and/or stronger aggregation of world effects while preserving equivalent underlying gameplay state.

## Architecture requirements

The combat design should keep gameplay rules separate from Bevy presentation.

Conceptually:

Combat decision
-> attack/movement state
-> animation/timing
-> hit resolution
-> damage/injury result
-> structured combat presentation events

Presentation/audio systems consume those results and handle:

- animation;
- movement/choreography visuals;
- hit reactions;
- blood and gore;
- screen effects;
- text feedback;
- sound/music.

Do not make renderer-specific code authoritative over combat outcomes.

Attack definitions should become data-driven enough that the system can eventually support additional sword moves and other weapon types without rewriting the combat state machine.

## Implementation-time tuning and validation

The architecture and player-facing rules are settled. Implementation may still tune and validate:

- exact Strong/Fast/Group timing, ranges, arcs, and combo windows;
- severity thresholds, damage formulas, injury catalogue, and recovery rates;
- weapon/armour definitions, regional coverage, and movement trade-offs;
- individual enemy attack patterns, perception limits, and behaviour profiles;
- semantic input bindings and touch-control placement;
- animation contracts, HUD density, feedback readability, and platform budgets;
- persistent blood/corpse representation and decay details;
- integration points with existing health, conditions, equipment, character-life, and save systems.

These are bounded implementation and balancing tasks. They do not reopen the agreed architecture or justify postponing its foundational contracts.

## Non-goals

- The first playable encounter is not intended to contain the complete breadth of weapons, enemies, injuries, or aftermath content.
- Do not replace the existing RPG/stat, health, condition, equipment, character-life, or persistence systems with parallel combat-only systems.
- Do not require every enemy to use the same attack set or behaviour profile.
- Do not require full simulation of animal scavenging, looting, or corpse removal in the first playable encounter.
- Do not make finished artwork or a unique asset for every equipment combination a prerequisite for functional combat.

## Relationship to #228

#228 remains the broad concept for the hybrid world/exploration/investigation/action-combat direction.

This document now provides the settled combat design contract. Implementation should proceed through the cohesive sequence below, with the roadmap tracking delivery status.

## Detailed combat specification — initial implementation contract

The following turns the design requirements above into an implementation-oriented baseline. These values are initial tuning values, not permanent balance values; they should be data-driven so they can be adjusted without changing the combat state machine.

### Combat state machine

A combat encounter is a continuous state machine rather than a sequence of menu turns.

```
Threat detected / Hostility established
  -> Approach / Position
  -> Engage
  -> Ready
  -> Attack Startup
  -> Attack Active
  -> Attack Recovery
  -> Combo Window
       -> next attack / defense / reposition
       -> Recovery complete -> Ready
  -> Enemy Attack Telegraph
       -> Enemy Attack Active
       -> Resolution
       -> Ready / Player Reaction
  -> Victory / Defeat / Disengage
```

Only one player action may be authoritative at a time. Presentation may animate several entities simultaneously, but gameplay resolution remains driven by the combat state and its timers.

The combat controller should maintain, at minimum:

- current target;
- player combat position relative to target;
- current player action;
- current action phase and phase timer;
- current enemy action/telegraph;
- combo count and combo quality;
- current defense state;
- pending/last structured combat result;
- encounter members and their combat state.

### Attack timing

The first sword should use three data-driven attack definitions.

| Style | Startup | Active | Recovery | Primary role |
| --- | ---: | ---: | ---: | --- |
| Strong | 0.45 s | 0.12 s | 0.55 s | committed damage/opening attack |
| Fast | 0.18 s | 0.10 s | 0.32 s | tempo/repositioning |
| Group | 0.32 s | 0.16 s | 0.48 s | multi-target control |

These are starting values for tuning, not animation requirements. Animation timing should consume the same phase contract so gameplay and presentation cannot drift apart.

Each attack also exposes:

- effective range;
- hit arc/cone;
- movement displacement;
- impact/poise value;
- damage modifier;
- combo transition eligibility;
- combo-window duration;
- interruption rules;
- defense interaction.

### Attack direction and positioning

The player does not need pixel-perfect directional movement during combat. The player nevertheless retains direct movement control at all times. After a short period of standing still, the system may make small local, collision-respecting corrections to keep close-range attacks and animations properly aligned. If the target moves out of immediate reach, the player must move to follow; assisted positioning never pursues or closes meaningful distance automatically.

For the initial sword:

- Strong uses the current target-relative facing and commits toward the target.
- Fast may include bounded attack displacement that changes combat position while respecting reachable space and collision.
- Group pivots around the current combat position and sweeps a broad arc rather than requiring manual aiming.

Actual contact geometry and circumstances determine the hit region automatically; the player does not select or aim at body parts. Relative position and facing may influence exposure and attack direction. All corrections and attack displacement must respect reachable space, terrain, collision, props, walls, and door state. The system must not teleport, pass through impassable geometry, oscillate around a target, or automatically chase a target that has moved away.

### Combo model

The combo counter represents successful continuation of attacks, not merely repeated button presses.

After an attack reaches its valid continuation point, a short combo window opens. The next attack pressed inside that window continues the combo. Pressing outside the window, being interrupted, or taking a decisive defensive reaction resets the combo.

Initial quality bands:

- Missed timing: no continuation; normal recovery.
- Good timing: continue combo normally.
- Precise timing: continue combo and increase combo quality.
- Sustained precise timing at roughly 3–4+ hits: unlock stronger presentation and a modest combat benefit.

The first implementation should avoid making high-combo execution mandatory for ordinary survival. Combo rewards should improve efficiency and presentation rather than becoming the only viable strategy.

Attack transitions should be data-driven. The initial sword may allow all three styles as follow-ups, but individual transitions can later be restricted when a move or weapon makes a transition inappropriate.

### Defense

Defense is an active timing decision rather than a permanent passive damage reduction.

The initial model is:

- Block: reduces incoming damage while the defense window is active.
- Parry: a short timing window around the enemy's impact that can negate the hit and create an opening.
- Failed parry: normal hit resolution applies; there is no free defense for mistiming.
- Successful parry: briefly interrupts or exposes the attacker and permits a strong counterattack window.

Initial tuning targets:

- defense startup: about 0.10 s;
- parry window: about 0.12 s around impact;
- post-defense recovery: about 0.30 s.

The exact controls are platform-specific but map to the same semantic actions. Desktop can use a keyboard/mouse defense input; Android should expose a persistent defense control beside the three attack controls.

### Enemy attacks and readable AI

Enemies should expose an attack sequence through the same timing model:

`Telegraph -> Startup -> Active -> Recovery`.

The telegraph is part of the gameplay contract, not merely an animation. Its duration and visual/audio representation communicate when a defense or repositioning decision is possible.

Enemy roles should modify timing, range, pressure, and behavior rather than simply multiplying damage/HP.

The first implementation should be able to represent at least:

- aggressive attacker;
- defensive/heavy attacker;
- swarm/light attacker.

Boss-specific behavior can extend the same model later.

### Targeting and encounter composition

Hostility establishes the encounter immediately, even before an attack is made. The initial target is selected using the nearest valid hostile target.

During combat:

- the current target remains locked while valid;
- defeated/invalid targets are removed from consideration;
- target selection can be changed explicitly when multiple enemies are present;
- the system should avoid unexpectedly changing targets simply because another enemy becomes closer;
- if the current target disappears, retarget using deterministic encounter rules.

Single-target encounters should remain simple. Multi-target encounters use the same state model, with Group attacks resolving against every valid target inside their defined arc/range.

### Hit resolution and injury

Combat resolution should produce a structured result instead of directly generating presentation text. The complete body-region and injury framework is foundational from the start, even though the first encounter uses a deliberately limited injury catalogue.

A result should contain enough information to determine:

- attacker and defender;
- attack style;
- hit/miss;
- blocked/parried;
- damage;
- impact/severity;
- relative attack direction;
- affected body region;
- resulting injury state;
- defeat/catastrophic state when applicable.

Body-region inference should remain simulation-level logic. It does not require separate physical hitboxes for every limb.

Initial severity bands remain:

`None -> Ordinary -> Serious -> Severe -> Catastrophic`.

Exact thresholds should be derived from weapon power, character capability, defense, attack quality, and existing RPG attributes during balancing rather than hard-coded into the presentation layer.

### Structured combat events

The combat system should emit typed/structured events such as:

- `ThreatDetected`
- `HostilityEstablished`
- `CombatStarted`
- `TargetChanged`
- `AttackStarted`
- `AttackPhaseChanged`
- `AttackConnected`
- `AttackMissed`
- `Blocked`
- `Parried`
- `DamageTaken`
- `InjuryApplied`
- `ComboChanged`
- `EnemyDefeated`
- `CombatVictory`
- `CombatDefeat`
- `CombatDisengaged`

Textual messages, animations, particles, blood, screen effects, and audio should consume these events rather than being generated by combat rules.

### Presentation/UI boundary

The future combat interface should replace the current three-item action menu with a persistent combat control surface.

The graphical gameplay HUD from #279 should provide the stable world/HUD shell; combat may temporarily take control of the primary-action region while preserving the player HUD and world context where useful.

The initial combat control surface should contain:

- Strong;
- Fast;
- Group;
- Defense;
- target/retarget control when multiple enemies exist;
- a compact timing/combo indicator;
- contextual combat feedback.

Desktop and Android use the same semantic combat actions. Android gets three clear attack buttons plus defense; desktop can use mouse/keyboard bindings without changing the underlying action model.

The combat screen should not require the old Ratatui-style stacked panels. Combat presentation should be spatial and action-oriented, with the world/actors occupying the visual focus and the controls kept compact.

### Relationship to the current implementation

The current `game::combat::resolve_action` turn-based `Attack / Guard / Flee` loop is the compatibility baseline that must remain functional until the real-time system is implemented. It should not be incrementally distorted into a hybrid of the two models.

When implementation begins, introduce the new combat state machine behind the existing gameplay/domain boundary, then migrate the Bevy combat presentation/input to consume the new state/events. The existing textual combat result semantics should be preserved where they remain useful.

This makes the migration a deliberate replacement of the combat encounter model rather than an accumulation of special cases in `bevy_combat.rs`.

### Implementation sequence

The implementation should be delivered as a small number of cohesive increments. The first playable encounter is a vertical slice of the intended architecture, not a disposable MVP that is later replaced. Keep initial content deliberately small—one enemy, one weapon, and a limited injury catalogue—but make the underlying systems extensible and authoritative from the beginning.

1. **Simulation and domain foundation:** data-driven attack/defense definitions, continuous combat state machine and timers, deterministic hit resolution, structured results/events, anatomical body-region outcomes, regional armour coverage, persistent injury state and direct consequence interfaces, recovery/treatment interfaces, and shared defeat resolution. Reuse existing health, conditions, equipment, character-life, and persistence systems. Add deterministic tests before presentation work.
2. **First playable single-target encounter:** one enemy and one sword with Strong/Fast/Group attacks, block/parry, enemy telegraphs, combos, small assisted positioning, unrestricted deliberate player movement, manual pursuit, disengagement, and the first complete threat/feedback cues. The limited injury catalogue must exercise the full anatomical and recovery framework rather than bypass it.
3. **World and encounter integration:** hostility and target awareness, encounter start/end transitions, persistent enemy state, cognition-appropriate recognition and memory, context-specific investigation/pursuit/return-home behaviour, and world consequences after escape or defeat.
4. **Presentation and platform integration:** refine the spatial combat HUD, animation contracts, hit reactions, accessible desktop keyboard and Android on-screen controls, armour/outfit composition, persistent blood/corpses, and audio through the structured event boundary (#230). A minimal usable presentation and controls are required for the first playable slice; this stage improves and expands them.
5. **Expansion:** additional weapons, attacks, injury types and treatments, enemy roles, multi-target encounters and Group resolution, surrender/capture contexts, and broader aftermath. Add content through data and existing extension points rather than rewriting core simulation.

Structured combat results/events, anatomical damage foundations, and assisted positioning are not deferred until after the playable slice. Exact attack timings, severity thresholds, equipment catalogues, input bindings, and presentation budgets remain tunable implementation details, not reasons to reopen the settled architecture.
