# The Ever-Unfolding Saga

A dark-fantasy RPG built in Rust: a personal saga set in a living world, experienced through adventure. The shipped game uses a Bevy graphical frontend while keeping gameplay and presentation models independent of the engine.

The game is inspired by the atmosphere and themes of dark fantasy: dangerous roads, forgotten places, strange characters, difficult choices, and a world that does not simply reset when a character dies.

## Features

- Procedurally generated world
- Character creation and inheritance
- Exploration and travel
- Threats and encounters
- Current turn-based combat implementation (planned direction: real-time spatial action combat)
- World reset and inheritance options on death
- Persistent world changes
- History/event tracking
- NPC memory, reactions, and faction reputation
- Quest system
- Base content loading and mod support foundation
- Bevy graphical user interface
- Keyboard interaction and clickable choices
- Optional ASCII portraits, item art, and location scenes

## Core Concept

The Ever-Unfolding Saga is a personal saga set in a living dark-fantasy world, experienced through adventure. The world exists before the player arrives and continues beyond the character's immediate attention. The player is not assigned a predetermined identity or grand destiny; they shape a life through the adventures they pursue, the relationships they form, and the consequences they leave.

Procedural systems provide breadth: new places, people, dangers, conflicts, resources, and opportunities. Authored content provides distinctive characters, quests, events, and stories whose quality depends on deliberate design. These approaches work together; endless generic quest generation is not a substitute for memorable authored experiences.

Major adventures should leave a sense of fulfilment and earned accomplishment, with room for reflection. Attachment and wonder enrich the experience without being mandatory ingredients in every adventure. Each adventure should be capable of feeling like a complete chapter within a larger, continuing life.

Players choose what matters to their characters, but TEUS is not a full life simulator or a catalogue of hundreds of professions. It focuses on a smaller set of interconnected activities with meaningful depth. The world shapes the opportunities available; the player decides which to pursue.

The world and its history can persist beyond a single character, allowing later lives to encounter and shape the consequences of earlier ones. Inheritance is one way the saga can continue, not a requirement that every character pursue a dynasty.

## Project Structure

```text
ever_unfolding_saga
├── data
│   ├── assets
│   ├── mods
│   └── base_content.json
├── docs
│   ├── archive
│   │   └── development-plan-v0.md
│   ├── design
│   ├── systems
│   ├── README.md
│   ├── architecture.md
│   ├── design-principles.md
│   ├── development-process.md
│   ├── android-build.md
│   └── itchio-publishing.md
├── src
│   ├── content
│   ├── game
│   ├── bevy_*.rs
│   └── ...
├── AGENTS.md
├── CHANGELOG.md
├── CHANGELOG-HISTORY.md
├── Cargo.lock
├── Cargo.toml
├── LICENSE
├── README.md
└── ROADMAP.md
```

`main.rs` starts the Bevy application. `bevy_app.rs` configures the engine, while the other `bevy_*.rs` modules adapt lifecycle, gameplay, records, combat, console, and interaction flows to the shared presentation layer.

`game.rs` contains the gameplay module façade and core gameplay modules.

`model.rs` contains the core game data structures and world model.

`persistence.rs` handles saving and loading the world and preserves compatibility with older save formats.

`presentation.rs` contains frontend-independent view models, while `input.rs` contains frontend-neutral semantic interaction events.

## Saves

Save files are stored as gzip-compressed JSON using a character-specific filename such as `ever_unfolding_saga_save_Ash Walker.json.gz`. The rebranded application uses a new private data directory, so existing installation data is not discovered automatically. Export important saves from the previous installation and import them into the new one before removing the old installation.

## Building

The project uses Rust, Cargo, and Bevy.

Build the project with:

```sh
cargo build -r
```

Run the game with:

```sh
cargo run -r
```

or run the built release directly:

```sh
./ever_unfolding_saga
```

### Release targets

Official release builds target Android (x86_64, aarch64, armv7), Linux (x86_64, aarch64), macOS (aarch64 / Apple Silicon), and Windows (x86_64, aarch64). Intel macOS (x86_64-apple-darwin) is no longer an official release target. The intended platform scope is desktop plus Android; iOS is not a target. Single-player gameplay and local saves are intended to work fully offline, and updates should remain player-controlled where the distribution platform permits.

Run the test suite with:

```sh
cargo test
```

## Design Philosophy

#### The world should remember.
Important actions should have consequences that can survive beyond a single character.

#### A life leaves traces.
Important actions and relationships can persist beyond a character. Death may close a life and expose its consequences to later lives, but inheritance supports the personal saga rather than defining it.

#### Systems should interact.
Quests, factions, NPCs, locations, combat, inventory, history, and world state should gradually become interconnected rather than existing as isolated mechanics.

#### Content should eventually be data-driven.
As the game grows, adding content should require less modification of the underlying engine.

#### Presentation should enhance the world.
Spatial gameplay is graphics-first: movement, exploration, atmosphere, and intended future action combat are presented spatially. Text remains essential for dialogue, descriptions, history, records, and contextual feedback. Preserve existing non-spatial actions where they fit; do not treat a text-first identity as a constraint on the intended game.

#### Keep the project maintainable.
Development should proceed incrementally, with the roadmap tracking delivered status and semantic versioning tracking releases. Current direction and implementation status are distinct; see [the canonical design principles](docs/design-principles.md).

#### Character experience comes first.
World simulation, economics, organisations, relationships, legacy, and procedural systems should create meaningful character experiences rather than turning the game into a remotely managed grand-strategy or maintenance simulator.

## Versioning

The project follows semantic versioning:

MAJOR.MINOR.PATCH

Development releases remain below `1.0.0` while the core systems and content are still being established.

## License

- Source Code: BUSL 1.1 (`LICENSE`) (converts to Apache License 2.0 on 2030-09-27)
- Game Content (everything under `data/`): CC BY-NC-ND 4.0 (`LICENSE-CONTENT`)
- Names and logos: `TRADEMARKS.md`. Third-party software: `THIRD-PARTY-NOTICES`.
- File-level licensing: `REUSE.toml`.

---

A world to explore, a life to shape, and adventures yet to unfold.
