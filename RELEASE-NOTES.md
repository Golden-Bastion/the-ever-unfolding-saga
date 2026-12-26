# v0.53.101 — A World Without Edges

The v0.53.x line transforms Irondahl from a collection of connected local maps into a continuous, traversable world. Explore beyond the boundaries of authored locations, cross between independently placed outdoor areas and interiors, follow physical passages through caves, and discover new frontier regions by reaching them on foot. Transitions preserve the character's position and movement through the world, including authored paths with bends and changes in elevation.

The world is now more persistent and active beyond the player's immediate surroundings. Roaming threats can pursue across connected areas, encounters in inactive areas continue through bounded world-time simulation, and ordinary NPCs can travel between locations according to their circumstances and established routes. Generated terrain is reconstructed deterministically from compact generation records rather than stored as permanent map snapshots, while changes made during play remain part of the world state.

This development line also expands authored spaces and their connections, introduces deliberate cinematic climbing through vertical cave passages, and establishes a unified spatial-area model for outdoor, interior, and underground environments. Movement and collision use continuous physical space while retaining the existing presentation.

**Save compatibility:** v0.53.x uses save format v11. Saves from earlier versions, including legacy JSON saves and saves created with unsupported map-generator versions, are not migrated and cannot be loaded. Start a new campaign when updating to this release.
