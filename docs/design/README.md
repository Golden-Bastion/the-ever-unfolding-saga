# Design specifications

This directory contains the detailed design contracts for TEUS. These documents describe intended behavior, scope, boundaries, and acceptance criteria; they are not implementation-status reports. The canonical high-level principles live in [../design-principles.md](../design-principles.md). The authoritative list and sequencing of unfinished work live in [../../ROADMAP.md](../../ROADMAP.md).

## Product and player experience

- [Narrative direction](narrative-direction.md) — canonical identity as a personal saga in a living world, emotional priorities, player/world agency, authored-versus-procedural narrative, and adventure principles.
- [Game vision](game-vision.md) — concise product vision and the relationship between world generation, content, simulation, and authored stories.
- [Primary player experience](primary-player-experience.md) — player agency, exploration and combat, world judgment, knowledge-dependent responses, pursuit, failure, death, and inheritance.
- [Challenge and difficulty](challenge-and-difficulty.md) — fixed world-driven challenge, no selectable or adaptive difficulty, preparation, fairness, failure, and accessibility.
- [Character lives and inheritance](character-lives-and-inheritance.md) — progression, ambitions, permanent life records, retirement, death, and successor continuity.
- [Livelihoods, preparation, and command](livelihoods-preparation-and-command.md) — focused interconnected pursuits, shared resources, trade, expedition preparation, and tactical command.

## World and simulation

- [Spatial gameplay](spatial-gameplay.md) — spatial exploration, investigation, contextual actions, dynamic encounters, and the intended action-combat transition.
- [World topology and seamless traversal](world-topology-and-travel.md) — connected geography, routes, frontier expansion, topology, and transition from the current graph/local-map model.
- [World scale and travel](world-scale-and-travel.md) — canonical physical units, scale hierarchy, travel duration, chunk-versus-region distinction, and current scale baseline.
- [3D spatial world and presentation](3d-spatial-world-and-presentation.md) — authoritative 3D gameplay space, geometry, movement, environmental modification, chunk streaming, persistence, and fully 3D presentation.
- [Procedural content generation](procedural-content-generation.md) — regional and location identity, inhabitants, opportunities, authored-content precedence, and deterministic generation.
- [World simulation](world-simulation.md) — gameplay goals, simulation domains, fidelity model, persistent consequences, and player-facing world evolution.
- [Simulation domains](world-simulation-domains.md) — domain responsibilities, state ownership, cross-domain mechanics, and shared infrastructure.
- [World simulation architecture](world-simulation-architecture.md) — authoritative state, domain processors, deterministic scheduling, time, events, persistence, resource budgets, fidelity, lifecycle, and diagnostics.
- [NPC behaviour](npc-behavior.md) — personality, perception, knowledge, decisions, navigation, group behavior, and fidelity transitions.
- [Social influence and organizations](social-influence-and-organizations.md) — loyalty/trust, cooperation, recruitment, assignments, group structure, and persistence.

## Presentation and content

- [Presentation direction](presentation-direction.md) — visual language, HUD hierarchy, character hub, map presentation, feedback, and desktop/Android adaptation.
- [World Map and Exploration Map](world-map-and-exploration-map.md) — complete cartographic world/region view, separate fogged player-navigation map, discovery boundaries, and shared geography.
- [3D visual direction](3d-visual-direction.md) — fully 3D world assets, low-to-mid-poly art quality, three-quarter camera, materials, animation, effects, and asset production.
- [Audio system](audio-system.md) — audio responsibilities, Verdandi integration, music/ambience/effects, sourcing, and provenance.
- [Startup recovery and safe mode](startup-recovery-and-safe-mode.md) — startup diagnostics, failure reports, safe-mode entry, and recovery limits.
- [Content system](../systems/content.md) — current content and mod-loading implementation, validation, and asset contracts.

## Combat

- [Real-time spatial combat](real-time-spatial-combat.md) — attack styles, timing, combos, defense, positioning, injuries, enemy behavior, and combat presentation.

## Historical or transitional records

- [Pixel-art visual direction](pixel-art-direction.md) — superseded production direction retained for historical rationale only.

- [Historical 2D-gameplay/3D-rendering proposal](hybrid-2d-gameplay-3d-rendering-history.md) — superseded proposal retained to explain the evolution toward authoritative 3D gameplay space. Not an active target.
- [World-topology compatibility audit](world-topology-compatibility-audit.md) — migration-era audit of identities and save contracts; consult when changing those compatibility boundaries, not as a second topology vision.

## Document boundaries

- Narrative Direction owns the narrative identity and emotional priorities; Game Vision summarizes the overall product promise; Primary Player Experience owns concrete player-facing behavior and consequences.
- Design Principles owns high-level cross-project principles. Detailed specifications may refine them but should not repeat the entire principle catalogue.
- World Simulation owns simulation goals and gameplay scope; Simulation Domains owns the domain map; World Simulation Architecture owns execution and technical simulation contracts.
- World Topology and Travel owns connectivity and topology; World Scale and Travel owns physical scale and journey expectations; 3D Spatial World and Presentation owns the authoritative spatial representation and streaming architecture; 3D Visual Direction owns the final world-art and rendering standard.
- Files under docs/systems own current implementation facts. Do not copy their implementation inventories into future design documents unless needed to explain a design constraint.

When adding or revising a specification, update this index and the relevant links. Prefer one canonical explanation plus concise cross-references over parallel documents that gradually disagree.
