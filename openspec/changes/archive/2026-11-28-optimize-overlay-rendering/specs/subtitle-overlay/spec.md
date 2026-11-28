# Spec Delta

## ADDED Requirements

### Requirement: Non-blocking overlay updates

The overlay SHALL accept a content update without waiting for that update to be rendered. Capturing, recognition, translation, and status processing SHALL continue while the overlay renders. A render failure SHALL be reported through the application's status path and SHALL NOT terminate the overlay backend or the pipeline. Hide and destroy SHALL remain ordered with pending updates: a pending show SHALL be discarded by hide, and destroy SHALL complete before the call returns.

#### Scenario: Slow render does not block the caller
- **WHEN** an overlay update is accepted and rendering takes longer than a pipeline tick
- **THEN** the caller continues capture, recognition, translation, and status work without waiting for the render

#### Scenario: Render failure is reported asynchronously
- **WHEN** rendering an accepted panel fails
- **THEN** the error is reported through the status path and the overlay remains available for later updates

#### Scenario: Hide discards a pending update
- **WHEN** hide is requested while an accepted panel has not been rendered
- **THEN** the pending panel is discarded and the surface is hidden

#### Scenario: Destroy flushes and releases
- **WHEN** destroy is requested while an update is pending
- **THEN** the pending update does not keep the surface alive and destroy completes before the call returns

### Requirement: Latest-wins update coalescing

When several content updates are accepted before the renderer draws the next frame, the overlay SHALL render only the newest accepted panel and SHALL discard older panels before shaping. An older panel SHALL NOT be displayed after a newer panel has been accepted. The first update on an idle overlay SHALL begin rendering without waiting for a timer or an additional update.

#### Scenario: Burst of streamed updates
- **WHEN** several streamed panel updates arrive while the renderer is busy
- **THEN** the renderer performs at most one render for the burst and displays the newest panel

#### Scenario: No stale panel after a newer one
- **WHEN** a newer panel is accepted before an older panel is rendered
- **THEN** the older panel is discarded and is never displayed

#### Scenario: Idle overlay starts immediately
- **WHEN** the first update arrives while the overlay is idle
- **THEN** rendering starts without waiting for another event

### Requirement: Observable overlay rendering

The overlay system SHALL record the duration of each render and the number of updates coalesced or discarded because a newer panel superseded them. These values SHALL be exposed in the application's diagnostics and logging without requiring a debug build.

#### Scenario: Render duration is visible
- **WHEN** an overlay update is rendered
- **THEN** its render duration is available in diagnostics and logs

#### Scenario: Coalesced updates are counted
- **WHEN** one or more accepted panels are superseded before rendering
- **THEN** the superseded-update count is available in diagnostics and logs
