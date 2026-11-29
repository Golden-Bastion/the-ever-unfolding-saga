# Equipment and Worn Appearance

Equipment is part of character state, not a renderer inference. An equipped record references an item instance already in the character's inventory and stores its stable equipment-definition ID, slot, and explicit character-part IDs. The inventory item remains the sole item instance; the equipment record does not duplicate it.

## Authoring

Campaign content may define `equipment_items` with a unique stable ID, exact item name, slot, and one or more `character_part_ids`. Every referenced character part must exist, use `explicit` selection, and declare the same slot. The runtime associates existing items with definitions by exact name only at the equip action; once equipped, saves retain the item instance ID and stable definition/part IDs.

Equipment parts are never selected by weighted appearance generation. They may be spatial-only entries with an empty portrait asset and an optional spatial atlas or placeholder colour. Missing artwork does not block equipment functionality. Mods can add or override equipment definitions by stable ID.

## Gameplay ownership

An item can be equipped only while its item instance is in the active character's inventory. Each slot has at most one equipped item. Equipping another item in an occupied slot replaces the current slot reference but leaves both items in inventory. Unequipping removes only the equipped reference. Quest item consumption and explicit inventory removal also remove the corresponding equipment reference.

This milestone does not grant equipment-derived combat or attribute bonuses. It establishes persistent item ownership, slot semantics, visible explicit layers, and inheritance boundaries; stat modifiers require a separately designed combat/equipment ruleset.

## Death, recovery, and inheritance

Death transfers the active character's inventory and equipped records into one persistent corpse. The corpse stores a renderer-neutral snapshot of the former character's stable appearance IDs, equipment layers, active conditions, draw ordering, slots, and fallback colours. It does not store image data, asset paths, GPU/Bevy handles, or a baked sprite.

The renderer resolves current mod assets by stable ID. When a part or asset is unavailable, the saved semantic layer remains as a geometric placeholder, preserving the former silhouette. The current corpse treatment is a static subdued use of the shared animation atlas; a dedicated downed-pose animation is not part of this increment.

Searching remains transfers the item instances to the current character as inventory and clears the corpse's equipment ownership references. Recovery never auto-equips the successor. The corpse's saved appearance remains on the body after it has been looted; it is no longer searchable. New characters begin with empty equipped-item state.

New fields use serde defaults, so old characters load unequipped and old corpses load without an appearance snapshot. The save envelope remains version 4.
