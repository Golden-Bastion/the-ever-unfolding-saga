# Persistence System

The persistence system stores world and character state while keeping inherited worlds compatible across character deaths and game versions.

## Internal storage

Each installation has one authoritative, application-managed game-data root.

- Desktop uses the operating system's local application-data directory.
- Android uses private application files storage.
- The root contains the save collection, installed mods, import staging folders, and game-managed configuration.
- The active root is not configurable from the Options screen. The process working directory is not used to locate saves, mods, or assets.
- External storage is accessed only when the player explicitly imports or exports a file through the Load screen.

Bundled base content and base-game art remain protected package resources. Bundled default mods are seeded into the internal mod catalog on first initialization. User-installed mods and mod preferences are managed in that same catalog.

## Save format

Saves use the existing JSON payload format compressed with gzip and are stored under the internal root's `saves/` directory. Character-specific filenames follow the form `ever_unfolding_saga_save_<character>.json.gz` after filename sanitization.

The current save envelope is version 4. Character equipment records reference inventory item IDs and stable equipment definitions; corpse records keep the former equipped references and stable appearance snapshot. These additions use serde defaults and do not require a save-envelope version change. Version 3 saves remain readable; their local maps default missing `rooms` and `doors` fields to empty collections, while preserving all saved terrain, positions, discoveries, and existing map geometry. Older character records default missing `known_evidence_ids`, `known_conclusion_ids`, `known_witness_reports`, `known_knowledge_claims`, and `equipped_items` to empty collections. Older NPC records default missing authored `content_id` to none, structured `witness_reports` and authored/acquired `knowledge_claims` to empty collections, and the local knowledge-exchange minute to zero. Older knowledge claims default missing original-basis/attribution provenance, revision, and deliberate-deception metadata to empty/false values. Older collected-claim entries default missing `source_npc_content_id` to none. Older corpse records default missing `equipped_items` and `appearance` snapshots to empty values. Older points of interest default missing mandatory evidence, alternative evidence, and conclusion prerequisite lists to empty. Older quest objectives default the optional presentation label to none. These additions use serde defaults and do not require a save-envelope version change.

The save envelope records the active mod dependencies at save time. Each dependency includes its stable mod ID, display name, and version. When loading, the game checks those dependencies against the active mod snapshot captured at process startup. Missing, disabled, or version-mismatched dependencies are reported before the player continues; the player may proceed at their own responsibility.

There is no general automatic mod upgrade or mod-content migration. The version 4 save reader includes a targeted version 3 compatibility path for the new local-map topology fields. Mod authors remain responsible for compatibility between their releases and saves that depend on them.

Legacy uncompressed `ever_unfolding_saga_save.json` payloads remain readable when encountered inside the current internal root. The new application identity uses a new private data directory, so saves from previous installations are not discovered automatically; export and import them explicitly before removing an older installation.

## Load screen: save management

The Load screen lists saved lives and owns the complete save-management workflow. Each save row offers Load, Export, and Delete; Import and Back remain in the fixed footer. The Load screen remains available even when the catalogue is empty so a fresh installation can import a save.

- Imported saves are parsed and validated before installation.
- Import never overwrites an existing save slot. A collision receives a distinct imported filename.
- Export validates the selected save and refuses to overwrite an existing destination.
- Delete permanently removes the selected save only after the player confirms in the shared destructive-action dialog.
- Desktop uses native file dialogs. Android uses the system document picker and copies the selected file into a private import staging directory before validation. Import staging is polled by the lifecycle Load flow, not by Options.
- Readable save entries in the Load screen show the character's full display name, level, world name and day, save-format version, and saved mod-dependency count. This metadata is read without reloading campaign definitions; unreadable files fall back to their filename.
- The current save envelope does not record the game release version or a creation timestamp. The displayed version is the save-format version, not the application version.

Collection-level backup and cloud synchronization are outside the current scope.

## World and character boundaries

Character-specific state includes progression, conditions, learned evidence IDs, collected knowledge claims, and the personal quest log. NPC-held authored claims persist with their source NPC; collecting one copies its statement and provenance into the current character's Casebook, and successors do not inherit that record. World-persistent state includes faction memories, completed quest deeds, corpses, physical local-map discovery/examination flags, history, event cooldowns, world time, and sparse outdoor surface vertex modifications. Surface deformation records are stored on the world using absolute global one-metre X/Z coordinates and elevation deltas relative to deterministic generated terrain; they are not owned by a loaded local map or runtime chunk.

When a character dies, the next character can inherit the world without inheriting the dead character's personal quest log, faction reputation, or learned evidence IDs. Corpse contents, physical local-map discoveries, and other persistent traces remain available to later lives.

## Saving and loading

Saving is tied to safe meditation rather than quitting. The start and load flows explicitly select compatible saves instead of silently loading a save. Loading preserves the selected save slot as the active path, including imported slots with collision-safe filenames.

Loading validates runtime references and reports broken or inconsistent save data clearly. Surface vertex modification records are normalized during world-load normalization: off-lattice coordinates and zero deltas are discarded, duplicate coordinates resolve to the last serialized record, and the resulting collection is sorted for deterministic reconstruction. The optional field defaults to empty in older saves, so this addition does not require a save-envelope version change.

## Compatibility

New save-envelope fields use defaults so saves created before mod dependency metadata remain loadable. Version 3 maps without room/door topology load with empty `rooms` and `doors` collections; the saved map is not regenerated and no room boundaries or doors are inferred. New saves are written as version 4. Malformed compressed data produces a stable invalid-data error rather than crashing through an unrelated failure.

## Design direction

Keep the save payload focused on persistent game state. Runtime-only campaign content is rehydrated from the current content definitions and active mod set instead of duplicated inside save files.
