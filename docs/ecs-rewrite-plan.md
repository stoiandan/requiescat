# Entity Component System Rewrite Plan

This document describes the target architecture for a full Entity Component System rewrite of Requiescat while preserving the application's current behavior. The goal is not to add a fashionable pattern. The goal is to make the program smaller, flatter, and easier to change by treating everything as an entity with optional components.

## Goal

Requiescat should have one domain center: a `World`.

The `World` owns:

- one ordered list of `EntityId`
- component stores keyed by `EntityId`
- resource stores for global collections such as people

There should be no model-level `Cemetery`, `CemeteryMap`, `Grave`, `Delimiter`, `GraveId`, `DelimiterId`, or parallel grave/delimiter vectors. UI may still say "cemetery", "grave", or "wall" where that is the user's language, but the domain model should not be built around those nouns.

## Core Shape

```rust
pub struct World {
    entities: Vec<EntityId>,
    next_entity_id: i64,
    geometry: HashMap<EntityId, Geometry>,
    appearance: HashMap<EntityId, Appearance>,
    registration: HashMap<EntityId, PersonRegistration>,
    style: HashMap<EntityId, Style>,
    people: People,
}
```

An entity participates in behavior by having components:

- `Geometry`: rectangle and rotation.
- `Appearance`: drawing color.
- `PersonRegistration`: GPS and tags for objects that can have people assigned.
- `Style`: wall, road, or future styled-object variants.
- `People`: resource store for person records, keyed by `PersonId`, with optional `registered_entity: EntityId`.

The rules become simple:

- If an entity has `Geometry`, it can be placed, moved, rotated, hit-tested, rendered, and exported.
- If an entity has `Appearance`, it has a color.
- If an entity has `PersonRegistration`, people may be registered to it.
- If an entity has `Style`, it renders as a styled line/object instead of a filled registration object.
- If a person references an entity that no longer has `PersonRegistration`, the assignment is invalid and must be cleared.

## Storage Shape

The database should keep the same flat shape:

```sql
map_objects(
  id,
  z_index,
  x,
  y,
  width,
  height,
  rotation_degrees,
  color,
  gps,
  tags,
  style
)

persons(
  id,
  first_name,
  last_name,
  date_of_birth,
  date_of_decease,
  registered_entity,
  tags
)
```

Persistence should load one ordered stream of map object records and one stream of people. It should not load separate grave and delimiter collections. Saving should iterate `world.objects()` once.

## Public API Direction

The public model API should move away from compatibility names:

Prefer:

```rust
world.spawn_registration_object(rectangle, color)
world.spawn_styled_object(rectangle, color, style)
world.remove_entity(entity)
world.entity_at(point)
world.registration_entity_at(point)
world.styled_entity_at(point)
world.object(entity)
world.registration_objects()
world.styled_objects()
world.update_object(entity, update)
world.register_person(person, entity)
world.unregister_person(person)
world.people_registered_to(entity)
```

Avoid:

```rust
world.add_grave_with_color(...)
world.add_delimiter_with_color_and_style(...)
world.erase_grave(...)
world.erase_delimiter(...)
world.grave(...)
world.delimiter(...)
world.graves()
world.delimiters()
```

The app can still call UI actions `DrawGrave` or `ToolDelimiter` if that is the visible workflow, but those actions should translate into generic world operations at the boundary.

## Rewrite Phases

### 1. Rename Core API To ECS Vocabulary

Replace compatibility methods in `MapWorld` with ECS names.

- `add_grave_with_color` -> `spawn_registration_object`
- `add_delimiter_with_color_and_style` -> `spawn_styled_object`
- `erase_grave` / `erase_delimiter` -> `remove_entity`
- `grave_at` -> `registration_entity_at`
- `delimiter_at` -> `styled_entity_at`
- `grave` -> `registration_object`
- `delimiter` -> `styled_object`
- `graves` -> `registration_objects`
- `delimiters` -> `styled_objects`
- `search_graves` -> `search_registration_objects`
- `update_grave` -> `update_registration_object`
- `assign_person_to_grave` -> `register_person_to_entity`
- `people_in_grave` -> `people_registered_to`
- `grave_for_person` -> `registered_object_for_person`

Keep behavior unchanged. Rename tests with the same language.

### 2. Collapse `MapObject`

`MapObject` currently acts as a reconstructed view of components. Keep it only if it is useful as a read/write DTO. Otherwise replace it with a slimmer `ObjectSnapshot` or direct component access.

Target:

```rust
pub struct ObjectSnapshot {
    id: EntityId,
    rectangle: MapObjectRectangle,
    color: MapObjectColor,
    rotation_degrees: f32,
    gps: Option<MapObjectGps>,
    tags: Tags,
    style: Option<MapObjectStyle>,
}
```

If this remains, it should be explicitly called a snapshot, not a domain entity.

### 3. Flatten UI Boundaries

`map_editor.rs` is the largest remaining concentration of complexity. Split by state and workflow, not by old domain nouns:

- `editor/state.rs`: editor struct and persistent state.
- `editor/update.rs`: message handling.
- `editor/person_panel.rs`: person forms and directory.
- `editor/object_panel.rs`: selected object details and tags.
- `editor/map_tools.rs`: tool-specific actions.
- `editor/view.rs`: top-level layout.

Do this only after the world API is generic, so the extracted modules do not inherit `grave` and `delimiter` as model concepts.

### 4. Merge Or Delete Thin Types

Review each model file and keep it only if it protects a real invariant:

- Keep `PersonDate`: it validates date strings.
- Keep `MapObjectGps`: it validates coordinates.
- Keep `Tags`: it owns parsing/searching tag text.
- Consider whether `MapObjectRectangle` should stay. It owns useful geometry behavior, so it likely should.
- Keep `EntityId` and `PersonId`: they prevent accidental ID mixing.
- Delete any type that only forwards fields without invariants or behavior.

### 5. Rewrite Persistence Around Components

Persistence should translate rows into snapshots/components and hand them to `World::from_records`.

Rules:

- One SQL query for `map_objects`.
- One SQL query for `persons`.
- No persistence structs named `Grave`, `Delimiter`, `Cemetery`, or `Map`.
- Schema validation should reflect the flat table and `registered_entity`.
- Tests should assert row round-trip behavior using generic object language.

### 6. Keep Functional Parity

The rewrite is complete only when these behaviors still work:

- Create/import/open/export/delete SQLite files from the library.
- Draw registration objects.
- Draw styled wall/road objects.
- Move, rotate, erase, duplicate, and recolor objects.
- Add, edit, search, and tag people.
- Register and unregister people to/from registration objects.
- Store and clear GPS coordinates.
- Search registration-object tags.
- Browse person and registration-object directories.
- Export the map as PDF.
- Autosave after persistent edits.
- Preserve English/Romanian localization.
- Keep updater and packaging behavior unchanged.

## Verification

Every phase should end with:

```sh
cargo check
cargo test
```

Before final delivery, also run the full project verification:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo build --release --bin requiescat --bin requiescat-updater
```

If `cargo fmt` touches unrelated pre-existing formatting, restore that unrelated diff.

## Implementation Prompt

Use this prompt for the full rewrite:

```text
You are working in the Requiescat Rust/Iced codebase. Rewrite the program toward a true Entity Component System architecture while preserving functional parity.

Current direction:
- The domain center must be a single `World`/`MapWorld`.
- The world owns one ordered `Vec<EntityId>`.
- All behavior comes from component stores keyed by `EntityId`.
- People are a resource store, not a separate domain aggregate.
- Persons register to a generic `EntityId`.
- There must be no model-level `Cemetery`, `CemeteryMap`, `Grave`, `Delimiter`, `GraveId`, `DelimiterId`, `MapObjectId`, or separate grave/delimiter vectors.
- User-facing UI copy may still use cemetery/grave/delimiter if that is useful to users, but model, persistence, and core APIs should use ECS vocabulary.

Target components:
- Geometry: rectangle and rotation.
- Appearance: color.
- PersonRegistration: GPS and tags for entities that can have people registered.
- Style: wall/road/future styled-object rendering.
- People: resource keyed by PersonId, with optional registered_entity: EntityId.

Rewrite strategy:
1. Rename core APIs from grave/delimiter vocabulary to ECS vocabulary:
   spawn_registration_object, spawn_styled_object, remove_entity, registration_entity_at, styled_entity_at, registration_object, styled_object, registration_objects, styled_objects, update_registration_object, register_person_to_entity, unregister_person, people_registered_to, registered_object_for_person.
2. Keep behavior identical while renaming. Update callers and tests.
3. Collapse wrapper layers and delete files that only forward calls.
4. Keep small value types only when they validate invariants or provide meaningful behavior.
5. Keep persistence as one `map_objects` stream plus one `persons` stream.
6. Split `map_editor.rs` by workflow only after generic world APIs are in place.

Functional parity checklist:
- Library create/import/open/export/delete works.
- Drawing registration objects works.
- Drawing styled wall/road objects works.
- Move/rotate/erase/duplicate/recolor works.
- People can be created, edited, searched, tagged, registered, and unregistered.
- GPS coordinates can be edited, saved, cleared, and rejected when invalid.
- Search highlights matching registration objects.
- PDF export still renders objects, labels, grid, and styled objects.
- Autosave semantics remain unchanged.
- Localization remains intact.

Engineering constraints:
- Prefer deletion and flattening over adapter layers.
- Do not preserve backwards-compatible model APIs unless a caller still truly needs them.
- Do not introduce a generic ECS crate; this app only needs simple typed component maps.
- Keep changes behaviorally scoped and run `cargo check` and `cargo test` after each major phase.
- Do not revert unrelated user changes.

Deliverable:
- A smaller codebase with fewer files and less old vocabulary in model/persistence/core.
- Passing `cargo check` and `cargo test`.
- A concise summary listing deleted files, renamed APIs, and any remaining UI-only cemetery/grave/delimiter wording.
```
