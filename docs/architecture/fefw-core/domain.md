# Architecture — Domain Model

`SaveFile` is the save aggregate root. It owns the decoded container, block table and payload
tree and locates child aggregates on demand. Save File Format Specification owns exact field
layouts, encodings, constants and preserved byte regions; Infrastructure owns structural edit
safety. This document defines aggregate and mutation responsibility.

## Aggregates

| Aggregate | Domain responsibility |
| --- | --- |
| Unit | Identity, class, progression, HP, gained stats, masteries, class history, inventory and skill lists |
| Convoy | Warehouse slots, serialization, normalization and salvage |
| Support matrix | Support points and conversation flag-name construction |
| Flag registry | Original flag maps, narrow/wide values and occurrence identity |
| Economy | Currencies and campaign settings |
| Mount and legion pools | 200 rides and 300 legions; unused slots use single-byte `0x00` markers |
| Unit preset | JSON import/export of supported identity, class, progression, HP, stat and mastery values |

Core also owns language-free format capability, workspace identity and coverage vocabulary.
Workspace IDs use FNV-1 64 over the canonical folder path; PathKey preserves Unix path components
losslessly. Coverage exclusions are defined with capture in Workspace Storage.
Those types do not introduce a workspace session, history database or transaction service into
the save engine.

## Mutation mechanisms

Fixed-width writers change validated fields in place. Changes to record length, collections or
flag width use the shared aligned splice mechanism and validate structural read-back before
installation. Domain APIs reuse the same writers for editing and baseline reconstruction.
Unknown fields and opaque regions retain the format specification's preservation behavior.
Single-slot and batch convoy replacement share checked construction and preserve attached item data
when the item identity is unchanged.

Currency and settings mutation fails when its required block is missing. Economy parsing checks
the block boundary before payload reads; settings writes receive the bounded Header block.
Preset JSON errors retain contextual corruption information. Built-in god-mode and base-reset
presets use the same supported preset fields.

Flag width changes rewrite the entry in its original map. Addition, removal and restoration
serialize that map through the same structural edit path, preserving its identity rather than
moving entries to a different map. Support point writes preserve the entry's uninterpreted extra
word while applying the supported point range.

## Unit lifecycle and identity

Creation requires an existing record as the template for skill-list section count and rejects
an existing Person ID. New units start at level 1 with zero EXP, current HP and HP stock 20,
pending and maximum HP stock zero, and empty inventory, arts, skills, masteries and class history.

Loaded saves may contain duplicate Person IDs. Those IDs are game identity and are not sufficient
for workspace record identity. Count and Person-ID lookup inspect record headers without parsing
every unit body. Record replacement and reinsertion support baseline reconstruction; reinsertion
uses one aligned splice that relocates references to surviving records.

## Capability boundary

Format capability evaluates supplied profile and layout facts without loading catalogs, mutating
the save or checking file permissions. The application combines it with command and file guards.
The complete profile, scope and capability decisions belong to Editor Format Capabilities.

## Implementation entry points

`crates/fefw-core/src/domain/` owns these aggregates. `save_file.rs` coordinates aggregate access
and structural publication; `convoy_topology.rs` owns format capabilities; `identity.rs` and
`coverage.rs` own shared workspace vocabulary. Update these references when responsibility moves.
