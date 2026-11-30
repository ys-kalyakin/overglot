# Design

## Context

The subtitle region is a single normalized rectangle used by the picker, the
global config, per-game profiles, capture crop, and overlay placement. See
`proposal.md` for motivation and the spec deltas for required behavior.

- `overglot-core` owns normalization and validation; `Region` is currently
  `Copy` and serializes as `x`, `y`, `w`, `h`.
- `crop_region` copies the base rectangle's pixels row by row. OCR preprocess
  converts RGBA to RGB, so transparent black becomes black and is ignored.
- The picker is a pure `SelectionState` plus a Wayland shell. Pointer events do
  not carry modifiers; the keyboard handler receives modifier updates but
  currently discards them.
- Config and profiles parse through raw, defaulted structs and validated
  constructors, then serialize through derived `Serialize`. Older files have no
  cutout list.

## Goals / Non-Goals

**Goals:**

- Persist edge-attached cutouts without breaking existing config or profile
  files and without a version bump.
- Validate cutouts once in core so picker, config, and profiles share the rules.
- Keep the base crop size and overlay placement unchanged; only excluded pixels
  are masked.
- Keep picker interaction predictable: Shift+drag adds, normal drag replaces,
  confirm saves, cancel keeps.

**Non-Goals:**

- Arbitrary polygons or holes detached from the base edge.
- Individual cutout selection, editing, or deletion; redrawing the base clears
  them.
- Guaranteeing that cutouts leave a connected or OCR-friendly remaining shape.
- Moving the overlay around cutouts; placement keeps using the base bounding
  box.
- An in-settings cutout editor or captured preview.

## Decisions

### Cutouts are absolute normalized rectangles inside `Region`

Add `Cutout { x, y, w, h }` in `overglot-core` using the same normalization as
`Region`, and store `cutouts: Vec<Cutout>` in `Region`. Cutout coordinates are
absolute monitor fractions, not relative to the base rectangle, so rendering and
crop masking can use them directly and they scale with the region on resolution
changes.

`Region` keeps `Clone` but loses `Copy`; call sites clone where a value is used
twice. A `Vec` was chosen over a fixed-size `Copy` array because it needs no
custom serde or arbitrary cap. Alternatives rejected: coordinates relative to
the base (extra conversion everywhere), a polygon model (far beyond the
gesture), and recursive `Region` cutouts (nonsensical).

`Region` serializes cutouts with
`#[serde(default, skip_serializing_if = "Vec::is_empty")]`, each with the same
`x`, `y`, `w`, `h` keys. Files without cutouts parse as an empty list, and empty
lists are not written, so existing output stays byte-compatible until a cutout
exists.

### Cutout validation lives in core

`Cutout::new` checks finite values, positive size, and the `0..=1` square.
`Region::add_cutout` / `Region::with_cutouts` additionally require:

- the cutout lies entirely inside the base rectangle;
- it shares a non-zero-length segment with at least one base edge, with a small
  tolerance so clipped drags and corner cuts compare reliably;
- the cutouts do not cover the whole base area.

Overlaps are allowed and mask as a union. Adding a cutout that fully contains an
existing one drops the contained rectangle. Coverage is computed as the union
area over vertical strips, so overlaps are counted once. The remaining shape's
connectivity is not checked; see the risks.

A structured cutout error implements `Display` so the picker can show a specific
message and config/profile parsing can warn with the reason. Validation uses
normalized values, not pixels, because the picker validation size may differ
from the eventual capture size. The base rectangle must still satisfy the
existing 32x16 pixel minimum.

### Picker tracks a drag mode and a preview cutout

`State` stores the current Shift state from `update_modifiers`. Left press with
Shift starts a cutout drag; otherwise it starts a normal region drag. A
Shift+left double-click does not confirm, because that gesture belongs to
cutout drawing.

`SelectionState` gains a drag mode and a pending cutout:

- Normal drag creates a fresh `Region`, so existing cutouts disappear as soon as
  the new base draft starts.
- Cutout drag clips the dragged rectangle to the active base (draft if present,
  otherwise the saved region), previews it, and commits it on release only if
  core validation accepts it. An invalid cutout sets a message and changes
  nothing.
- With no draft, a valid cutout promotes the saved region to the draft first, so
  an invalid cutout does not create a draft as a side effect.
- Confirm stores the draft including its cutouts; cancel returns the previous
  region clone unchanged.

The preview is a separate optional cutout passed to rendering. This keeps an
invalid in-progress drag visible for feedback without mutating the draft.

Rendering dims the whole output, clears the active base (draft or saved), re-dims
each cutout, draws the banner, then outlines the saved base in white, the draft
base in yellow, and cutouts (including the preview) in a distinct red. Saved
cutouts are visible on reopen; once a new draft exists, only the draft's
cutouts are shown. The banner and Capture-page help gain a short Shift+drag
clause.

### Crop masks cutout pixels in place

The base crop is unchanged. After copying rows, `crop_region` maps each cutout
to source pixels with the same rounding convention as the base, intersects it
with the crop rectangle, and fills each covered row slice with zero bytes
(transparent black). Masking is idempotent for overlapping pixel rectangles and
costs only the excluded area.

Masking before the pipeline gate means fixed HUD content also stops affecting
change detection. Alternatives rejected: cropping separate pieces and stitching
(complex layout and OCR handling), filtering after OCR (too late), and relying
only on per-game filter patterns (manual and brittle).

### Persistence reuses the raw config and profile paths

`RawRegion` and `RawProfileRegion` gain `cutouts: Vec<RawCutout>`, defaulted to
empty; `RawCutout` mirrors `x`, `y`, `w`, `h`. Parsing builds the validated base
first, then applies `Region::with_cutouts`. If the base is valid but the cutout
list is not, the parser logs a warning with the cutout error and keeps the base
with no cutouts. An invalid base keeps the existing default-region behavior.

Saving uses the derived `Region` serialization, so cutouts are written only when
present. `ProfileDoc` clones the region because `Region` is no longer `Copy`.
`CONFIG_VERSION` and the profile version stay unchanged; old files load without
migration and older binaries ignore the unknown key.

### Settings shows a count, not an editor

The Capture page reads the saved region, keeps the existing geometry readout,
and adds an "excluded pieces" value row only when `cutouts().len() > 0`. Help
text explains Shift+drag. There is no per-cutout control; the picker is the only
editor, matching the saved-cutout behavior the user chose.

## Risks / Trade-offs

- **Cutouts can remove useful subtitle pixels or leave thin/disconnected
  slivers** → the picker previews the excluded area, rejects full coverage, and
  docs state the limitation. Users can redraw the base and re-add cuts.
- **No pixel-level minimum for the remaining shape** → a technically valid but
  tiny remainder can produce poor OCR. Accept for the first version; a later
  change can validate per-row/per-column remaining size.
- **Removing `Copy` from `Region` creates mechanical churn** → the compiler
  lists every site; most become `.clone()` or borrows with no behavioral change.
- **Shift state can be stale if pressed before the picker gains keyboard
  focus** → the picker grabs keyboard interactivity on open, modifier events
  update the state, and Shift pressed after opening always works. Verify on KDE
  Wayland in the manual checklist.
- **Longer banner text may overflow on narrow outputs** → keep the added clause
  short and verify the existing banner layout on 16:9 and ultrawide outputs.
- **Pixel rounding can make normalized cutouts overlap in the mask** → masking
  is idempotent and cutouts already mask as a union, so the crop remains correct.

## Migration Plan

- Ship without a config or profile version bump. Existing files load with no
  cutouts; the next save omits the empty list.
- Rollback is safe: older binaries ignore the unknown `cutouts` key. They will
  drop cutouts if they rewrite the region, which is acceptable for a rollback.
- Manual verification: draw and confirm a cutout, confirm OCR ignores the
  excluded HUD, restart, switch profiles, and repeat at a different monitor
  resolution.

## Open Questions

None.
