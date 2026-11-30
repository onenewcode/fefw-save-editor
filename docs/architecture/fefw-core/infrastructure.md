# Architecture — Infrastructure Layer

The infrastructure layer implements the save container codec, hashing, decompressed payload
AST, biased pointer relocation, structural splicing, and single-file persistence. It has no
GUI, CLI, catalog, or workspace-service dependency. Binary field offsets and hash constants
are defined in the save-format specification; this document describes implementation behavior.

## Container codec

`SaveContainer::from_bytes` checks the outer magic, locates the compressed frame under the
save-format contract and decompresses it. Parsing does not reject checksum mismatches:
callers use `verify`, `header_ok`, or `payload_ok` separately.

The caller supplies the compression level. `to_bytes` serializes in this order:

1. Copies the payload when it contains embedded save magic, visits matching offsets in
   descending order, and recomputes FNV-1 32 for candidates with type marker `1` and an
   in-bounds body.
2. Compresses the resulting payload and appends it to the original header prefix.
3. Updates cached difficulty and mode when the container signature and payload summary exist.
4. Writes container size, inner magic, compressed length, payload FNV-1 32, and algorithm ID.
5. Validates the header checksum window and recomputes FNV-1a 32. An invalid window returns
   `SaveError::Corrupted`; serialization does not produce bytes with a skipped checksum.

The calling application owns compression-level policy for persisted saves and candidate read-back.

## Hashes and pointers

Format hash variants and their target fields are defined in the save-format specification.
SHA-256 supplies content identity and is not written into save-format fields. Opaque generated
identifiers combine time with a process counter.

Pointer decoding has signed and checked-usize forms; the checked form rejects negative targets.
Encoding preserves the supplied high byte. The save-format pointer contract owns bias, bit width
and representable range; callers must supply a representable target.

## Payload AST

`BlockTable::parse` decodes the root table pointer and its `(name_hash, block_start_ptr)`
entries. It uses each block's leading word as its end offset and resolves known names with
the FNV-1 32 lookup table. `SaveTree` records:

- `Node`: byte bounds, struct/leaf flags, and a parent index (`-1` for the root);
- `Ref`: pointer location, decoded target, end-pointer flag, and owner node index.

The walker requires aligned node starts. It follows struct member tables, treats recognized
format leaves as opaque, and records the secondary section pointer and section end pointers
inside unit records. Heuristic struct discovery limits member counts to 1 through 63 and
checks member-table and target alignment.

## Splice and relocation

Variable-length edits use `splice_with_tree`, the crate-private implementation behind the
public `splice` function. It requires a size delta divisible by four and an edited range
inside the owner's content: after its leading pointer and before its member table for a
struct, or before its end otherwise. A range that cuts through another node boundary is
rejected.

For an edit replacing `[at, stop)` with `insert`, relocation follows these rules:

1. Discard pointer references stored in the replaced range.
2. Shift surviving pointer locations at or after `stop` by the size delta.
3. Reject targets strictly inside the replaced range. For a pure deletion, also reject a
   surviving non-end pointer targeting `at`; it would otherwise alias the next object.
   An end pointer at `at` remains valid.
4. Shift targets after `stop`. At `stop`, shift non-end targets and end targets owned by the
   edited node or its ancestors; other end targets retain that boundary.
5. Reparse the candidate payload and compare surviving nodes' expected relocated intervals
   with the new interval set. New intervals are allowed only wholly inside the inserted
   byte range. An interval mismatch rejects the splice.

The result contains both the candidate payload and its parsed tree; `splice` returns just
the payload. `SaveFile` also rebuilds its block table before installing a structural change.
`copy_object` relocates internal pointers in a copied node, rejects references outside that
node, and leaves insertion to its caller.

## Single-file persistence

`SaveContainer::save_atomic` serializes first, preserves a one-time backup, then writes through
the shared temporary-file helper:

- `atomic_write` reserves a unique sibling `<path>.<pid>.<sequence>.tmp` with `create_new`,
  writes and flushes it, then renames it over the target. `atomic_copy` uses the same
  reservation, flush and rename pattern. Both attempt to remove temporary files on failure.
- Neither helper calls `File::sync_all` or syncs the containing directory. They do not establish
  power-loss durability; rename atomicity also depends on the platform and filesystem.
- `backup_once` copies an existing target only when the resolved backup does not exist.
  Adjacent backups append `.bak` to the full target path. If `FEFW_BACKUP_DIR` names a
  directory that can be created, external backups use
  `<backup>/<hash of canonical parent>/<slot_name>.bak`, keeping same-named slots from
  different source directories separate. Otherwise the target's parent directory is used.

Workspace capture, history, save transactions and export live in
`crates/fefw-ui/src/application/storage/`. That transaction implementation owns its temporary
writes, sibling pre-image backups and direct-copy rollback.

## Implementation entry points

`crates/fefw-core/src/infra/` owns format helpers. `container.rs` coordinates codecs, `ast.rs`
records structure, `splice.rs` owns relocation/read-back, and `snapshot.rs` owns single-file
persistence. Update these references and any affected mechanisms when source files move or split.
