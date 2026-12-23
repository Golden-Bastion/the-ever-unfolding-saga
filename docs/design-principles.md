# The Ever-Unfolding Saga — Canonical Design Principles

This document is the canonical home for cross-project product principles and constraints. It describes intended direction, not implementation status. Detailed specifications define how individual systems should realise these principles; the roadmap records what is implemented and what remains.

Older descriptions of TEUS as fundamentally text-first, a survival game, a full life simulator, or a death-and-legacy simulator are superseded. The intended experience is a personal saga in a living world, experienced through adventure. See [Narrative Direction](design/narrative-direction.md) for the complete creative direction.

## 1. Identity and player agency

- **Personal saga first.** The character's chosen life and adventures are the central experience. The world exists independently of the player; the player is not assigned a predetermined identity or grand destiny.
- **Player-shaped life, world-shaped possibilities.** The player decides what matters to the character, while the world's history, people, circumstances, capabilities, and consequences shape what is possible.
- **Character-centred control.** The player directly controls plausible character actions. NPCs, organizations, and the wider world retain their own agency.
- **A world larger than the player.** The character may influence individuals, communities, factions, settlements, or regions, but influence requires plausible knowledge, communication, proximity, authority, resources, and time.
- **Systems serve experience.** Simulation, economy, organizations, survival needs, progression, and legacy should create meaningful character experiences rather than compete with adventure or become detached management games.
- **Stories are invitations.** Authored stories and ambitions are opportunities, not mandatory routes. A character can pursue, ignore, abandon, or replace goals.

## 2. Adventure and presentation

- **Exploration and combat matter in their own right.** Exploration reveals places, people, stories, dangers, and opportunities. Combat should be engaging as an activity, not merely a tax paid to continue a quest.
- **Spatial gameplay is graphics-first.** Movement, exploration, environmental interaction, and intended future action combat are experienced spatially. Text remains important for dialogue, descriptions, records, history, and contextual feedback.
- **One coherent spatial experience.** Exploration, atmosphere, and combat share a consistent world view. Physical movement and contextual interaction take place in the world; broader records and complex decisions may use menus.
- **Contextual information.** Keep ordinary gameplay readable and uncluttered. Surface information and actions when relevant, while keeping detailed records and explanations accessible.
- **Player perspective limits character knowledge, not cartographic geography.** The character should not automatically know remote events, hidden motives, or facts they could not have acquired. Reports can be delayed, incomplete, biased, uncertain, or wrong. The World Map may depict the complete generated geography and ordinary locations as a cartographic representation; a separate Exploration Map applies the character's fog of war. Hidden secrets and gameplay knowledge remain governed by their own discovery rules.
- **Action combat is the intended direction.** The target combines real-time action, preparation, abilities, enemy behavior, positioning, timing, and tactical decisions. The existing turn-based implementation is transitional until a deliberate replacement is delivered.
- **The player remains part of large encounters.** Large battles should be experienced through the character's direct participation and plausible influence over nearby allies, not through a detached grand-strategy interface. Tactical orders may use slow motion; allies should remain capable of acting autonomously.

Detailed player-facing rules are in [Primary Player Experience](design/primary-player-experience.md), [Spatial Gameplay](design/spatial-gameplay.md), [Real-Time Spatial Combat](design/real-time-spatial-combat.md), and [Presentation Direction](design/presentation-direction.md).

## 3. World and simulation

- **A persistent, coherent world.** Geography, places, people, organizations, and world events should belong to one connected world that continues beyond the player's immediate presence.
- **Continuous spatial world.** The target is a progressively generated, physically traversable 3D world across outdoor regions, settlements, interiors, caves, and connected underground spaces. Technical chunks are loading units, not player-facing map boundaries.
- **Procedural breadth, authored quality.** Generation creates variety and context; deliberate authorship creates distinctive characters, places, quests, and exceptional experiences. Neither is a substitute for the other.
- **Simulation follows relevance.** Use detailed, event-driven, aggregate, generated, or deferred updates according to gameplay value and each system's guarantees. Off-screen simplification must preserve identity and meaningful causal outcomes.
- **One authoritative owner per fact.** World and character state must have clear ownership. Systems communicate through explicit queries, operations, and events rather than competing copies or unrestricted mutation.
- **Deterministic foundations.** Generation and authoritative simulation should be reproducible where required. Scheduling, concurrency, catch-up, and resource budgets must not make outcomes depend on thread timing.
- **Consequences are proportionate.** Actions may affect individuals, communities, organizations, or regions according to their significance and plausible causal reach. Not every action must change a kingdom or become a quest.
- **World-driven opportunities and challenge.** Events, threats, and opportunities follow world conditions rather than hidden player-level scaling. The character may encounter dangers beyond their capabilities and choose to prepare, avoid, retreat, or return.
- **Knowledge spreads through plausible channels.** Witnesses, travellers, records, allies, messengers, and organizations transmit information. Unwitnessed actions do not automatically become public knowledge.
- **Enpicieus coordinates, it does not own the world.** It coordinates simulation time, scheduling, dependencies, fidelity, and resource budgets; domain systems retain ownership of their rules and authoritative state.

Detailed responsibilities are in [World Simulation](design/world-simulation.md), [Simulation Domains](design/world-simulation-domains.md), [World Simulation Architecture](design/world-simulation-architecture.md), [World Topology and Travel](design/world-topology-and-travel.md), and [3D Spatial World and Presentation](design/3d-spatial-world-and-presentation.md).

## 4. Character, relationships, and society

- **Distinct people.** NPC behavior emerges from personality, capability, motivation, relationships, knowledge, and circumstances. Important characters may receive greater authored depth, but ordinary inhabitants should still have enough identity and autonomy to contribute to a living world.
- **Relationships are systemic and authored.** Values and traits influence behavior; actions, dialogue, events, and personal arcs make relationships legible. Companions may develop, disagree, change, or leave.
- **Social actions are contextual.** Persuasion, deception, intimidation, negotiation, recruitment, and command depend on motives, trust, loyalty, evidence, leverage, culture, capability, and risk.
- **Romance and family are optional.** Intimacy requires mutual attraction, compatibility, trust, consent, and circumstance. Family, children, retirement, and inheritance may matter to a character's chosen life but are not mandatory goals.
- **Life transitions have consequences.** Aging, retirement, and death may change the world. Former characters may remain as NPCs where plausible; a successor may continue a story, but succession is not guaranteed.
- **Legacy supports the saga.** The world can preserve actions, relationships, history, and institutions beyond a character's life. Death and inheritance are supporting systems, not the game's central identity.

See [NPC Behaviour](design/npc-behavior.md), [Social Influence and Organizations](design/social-influence-and-organizations.md), and [Character Lives and Inheritance](design/character-lives-and-inheritance.md).

## 5. Scope, challenge, and player understanding

- **Focused depth over exhaustive simulation.** TEUS is not a full life simulator, an exhaustive career catalogue, a full crafting or business-management simulator, a survival-maintenance game, or a grand-strategy game.
- **Supporting activities connect to shared systems.** Gathering, crafting, alchemy, trade, livelihoods, preparation, and command should reinforce exploration and adventure through shared resources, time, people, and organizations.
- **No selectable or adaptive difficulty.** Challenge follows coherent world rules. Accessibility options remove interaction and presentation barriers; they do not secretly rebalance threats.
- **Preparation is progression.** Knowledge, equipment, supplies, allies, relationships, tactics, and experience provide ways to meet demanding situations.
- **Failure is part of the world.** Failure, retreat, abandonment, injury, and death may have lasting consequences. Do not script inevitable defeat or guarantee success.
- **Make complexity understandable.** Surface relevant choices, known costs, causes, effects, and uncertainty without exposing every calculation or granting the character omniscience.
- **Permit plausible attempts.** Block true impossibilities, but do not silently prevent an action merely because it is risky, unlawful, difficult, or socially unacceptable.
- **Do not balance away coherent outcomes.** Fix exploits that break rules, infinite loops, and nonsensical results; do not eliminate every advantage or emergent strategy simply for symmetry.
- **Crime is not a separate justice simulator.** Offenses are punishable by death, with local custom, authority, evidence, and circumstances shaping recognition and retaliation. A general prison, trial, or sentencing simulation is outside scope.

See [Challenge and Difficulty](design/challenge-and-difficulty.md), [Livelihoods, Preparation, and Command](design/livelihoods-preparation-and-command.md), and [Primary Player Experience](design/primary-player-experience.md).

## 6. Content, persistence, and technical foundations

- **Data-driven content and modding.** Keep authored content configurable where appropriate. Provide documented formats, validation, stable IDs, explicit extension points, dependency/conflict reporting, and practical recovery guidance.
- **Authored content retains precedence.** Procedural systems may provide context and variation, but must not overwrite distinctive authored characters, places, or stories.
- **Protect persistent stories.** Use reliable saves, recoverable backups, schema versions, validation, explicit migrations, and clear warnings when compatibility cannot be guaranteed.
- **Campaign mod configuration is fixed.** A campaign records its exact mod configuration; changing that configuration requires a new campaign to protect consistency and save integrity.
- **Mod capabilities are explicit.** Define permissions by mod type, validate content, warn about powerful capabilities, and isolate risky extensions where practical. Support file-based distribution; an official marketplace is not required. Dedicated editors should follow demonstrated workflow needs.
- **Separate responsibilities deliberately.** Keep gameplay rules independent of Bevy presentation and platform input where practical. Create modules or crates when ownership, reuse, testing, or independence justifies them; avoid premature abstraction.
- **Audio is integrated but independently developed.** Music, ambience, sound effects, and feedback reinforce atmosphere and gameplay. Audio development belongs in the separate Rust library Verdandi; the game consumes its interfaces rather than duplicating its responsibilities.
- **Use a 3D-first asset and animation pipeline.** Combine authored signature models with procedural variation, reusable components, rigged animation, and automated validation. 2D world sprites are transitional fallbacks, not the final visual target.
- **Resilience must be diagnosable.** Validate important state, recover safely from expected failures, preserve useful diagnostics, and never conceal serious defects or silently corrupt data.
- **Test behavior at multiple levels.** Use unit and integration tests, simulation invariants, reproducible scenarios, and manual playtesting. Provide in-game development tools and a developer console without exposing them during ordinary play.

See [Content System](systems/content.md), [Persistence System](systems/persistence.md), [Architecture](architecture.md), and [Audio System](design/audio-system.md).

## 7. Platforms and future compatibility

- **Single-player first.** Do not make multiplayer a current design constraint, but avoid needless architectural choices that would make future cooperative play impossible.
- **Desktop and Android are first-class targets.** Adapt controls, layouts, rendering, and presentation to each platform. iOS is not a project target.
- **Hybrid input.** Support touch, mouse/keyboard, and controllers where practical, with platform-appropriate layouts and consistent underlying gameplay actions.
- **Offline-capable single-player.** Core gameplay, simulation, and local saves work without an internet connection. Optional conveniences may use connectivity.
- **Player-controlled updates.** Updates should not unexpectedly interrupt play; players decide when to download and install them where the distribution platform permits.
- **Accessible and localisable.** Build localisation-ready content and translation workflows. Provide accessible defaults and progressively expand control, visual, audio, and interface accommodations without introducing hidden difficulty changes.
- **Scalable hardware tiers.** Define realistic minimum and recommended hardware targets. Adapt rendering, effects, simulation frequency, and optional features while preserving the core experience across supported systems.

## 8. Product evolution

**Vision over prototype preservation.** The intended game and player experience—not the current implementation—is the source of truth. Prototype code, data models, generated worlds, placeholder assets, and technical decisions may be redesigned or discarded when they constrain the intended experience. Preserve meaningful player progress when practical, but do not confuse that with preserving every prototype artifact. Backward compatibility protects players; it is not an end in itself. Make consequential breaking changes deliberate and document their effects.

## How to apply these principles

- Treat this document as the canonical source for cross-project product principles.
- Use the linked detailed specifications for system-specific rules; do not copy this entire catalogue into them.
- Distinguish intended direction from implemented behavior. The roadmap and system references are the sources for current status.
- A milestone may defer a long-term principle without contradicting it, provided the deferral is explicit and the delivered behavior remains coherent.
- When a principle changes, update this document and the affected detailed specification, then remove stale copies elsewhere.

The complete documentation hierarchy is defined in the [documentation index](README.md); the [design specification library](design/README.md) contains the detailed system contracts.
