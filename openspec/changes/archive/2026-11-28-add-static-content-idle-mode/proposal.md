# Proposal

## Why

The pipeline samples and OCRs the subtitle region at a fixed cadence even when
the region shows static content — held dialogue boxes, menus, cutscene holds.
Changed-frame gating only skips bit-stable frames; animated backgrounds and
compression noise inside the region defeat it, so OCR reruns every sample and
duplicate suppression pays for the same text indefinitely. Menu-heavy games
hold static frames for minutes at a time, burning CPU for no new subtitles.

## What Changes

- Add an optional static-content idle mode to the pipeline loop. When
  recognized text content stays similar across a configured number of
  consecutive OCR passes, the pipeline enters an idle lock: OCR and translation
  work stop while the overlay keeps showing the last state.
- Hysteresis unlock: the idle lock releases only when the region change
  exceeds a higher unlock threshold than the one used to enter idle, and not
  before a configured minimum idle time. This prevents rapid idle/active
  cycling from borderline frames and OCR noise.
- Adaptive sampling cadence. While frames show no change the pipeline stretches
  the sampling interval through an active/idle/deep-idle ladder; when change
  returns after a long still period, a brief fast-detection burst at the active
  interval ensures the start of a new dialogue is not missed. The capture
  session itself stays up; only the sampling cadence changes.
- The idle mode is enabled per game profile, defaulting to off when the
  profile does not set it, mirroring the text reveal mode pattern. Lock
  thresholds, similarity threshold, minimum idle time, and the sampling ladder
  values are global settings with documented defaults.
- Pause/resume semantics are unchanged; manual pause remains available and
  overrides the idle mode.
- New diagnostics: idle-lock enter/exit events, time spent in idle lock,
  sampling interval transitions, and fast-detection bursts.

## Capabilities

### New Capabilities

(none)

### Modified Capabilities

- `auto-translation-pipeline`: new requirements for content-stability idle
  locking (similarity across consecutive OCR passes, minimum idle time) and
  hysteresis unlock on region change, plus a requirement for adaptive sampling
  cadence with a fast-detection burst after long stillness; the diagnostics
  requirement gains idle-lock and cadence counters.
- `game-profiles`: the fixed set of per-profile overrides gains the
  static-content idle mode toggle, persisted per profile and applied to the
  running pipeline on profile switch without restart.
- `app-settings`: the settings UI exposes the per-profile idle mode toggle in
  the Profiles section and the global idle thresholds in the Capture or
  Advanced section, persisted with the existing debounce-and-save behavior.

## Impact

- `crates/overglot-app/src/pipeline/` and `crates/overglot-app/src/runtime/`:
  idle-lock state machine, hysteresis thresholds, adaptive sampling cadence in
  the loop.
- `crates/overglot-settings/src/config.rs`: new global and per-profile
  settings fields with defaults and migration for missing values.
- `crates/overglot-app/src/settings_ui/`: Profiles and Capture/Advanced page
  controls.
- Capture crates keep their interfaces; no change to the PipeWire session
  lifecycle.
- Out of scope: offline OCR scheduling, region-translator overlay UX (hover
  markers), and CPU capping of the OCR engine itself.
