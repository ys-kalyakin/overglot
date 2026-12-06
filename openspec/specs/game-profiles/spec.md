# game-profiles Specification

## Purpose

Defines named per-game configuration overrides, their lifecycle, active selection, migration, and launch-time activation.

## Requirements

### Requirement: Named per-game profiles
The system SHALL maintain named profiles that override a fixed set of game-specific settings — subtitle region, source-language mode, target language, game information, dialogue advance mode, subtitle text reveal mode, static-content idle mode, OCR contrast enhancement, in-place line grouping mode, overlay placement mode and gap, optional manual overlay coordinates, recognized-text filter patterns, and translation style — on top of global settings. Provider, credential, OCR models and engine tuning, capture backend and output, pipeline timing, and overlay appearance SHALL remain global.

#### Scenario: Create a profile
- **WHEN** the user creates a profile named `Elden Ring`
- **THEN** the profile becomes selectable, uses the global defaults for its overrides, and starts with an unconfirmed region and language pair

#### Scenario: Apply overrides
- **WHEN** the active profile sets Japanese-to-Russian, a subtitle region, game notes, manual advance mode, `instant` text reveal, OCR contrast enhancement, the `fantasy` translation style, a manual overlay position, and a vehicle-plate filter
- **THEN** the effective configuration uses those values while the global provider, OCR engine tuning, capture, timing, and overlay appearance settings stay unchanged

#### Scenario: Global settings are shared
- **WHEN** the user changes the provider, credential, overlay font, or overlay colors while one profile is active
- **THEN** the change applies to every profile and does not create a per-profile copy

#### Scenario: Different styles per profile
- **WHEN** profile A selects `gangster` and profile B selects `military`
- **THEN** each profile keeps its own style and switching between them changes the style used for subsequent translations

#### Scenario: Different overlay positions per profile
- **WHEN** profile A places the overlay over the subtitles and profile B places it below them
- **THEN** each profile keeps its own mode, gap, and manual coordinates and switching applies the selected position

#### Scenario: New profile starts from defaults
- **WHEN** the user creates a profile without duplicating another
- **THEN** it does not inherit the previous profile's game information, language pair, translation style, text reveal mode, OCR contrast mode, filter patterns, region confirmation, or manual overlay position

#### Scenario: Idle mode is per profile
- **WHEN** the user enables the static-content idle mode for one profile
- **THEN** only that profile has it enabled and the other profiles remain off

### Requirement: Profile lifecycle
The system SHALL let the user create, duplicate, rename, delete, and select profiles. Duplicating SHALL copy the source profile's overrides and setup confirmations. Renaming SHALL preserve the profile's overrides, confirmations, and active selection. The `default` profile SHALL NOT be deletable; deleting the active profile SHALL select `default`.

#### Scenario: Duplicate a profile
- **WHEN** the user duplicates a complete profile
- **THEN** the new profile has the same overrides and confirmed region and languages, and the source profile is unchanged

#### Scenario: Rename a profile
- **WHEN** the user renames a profile
- **THEN** its display name changes while its overrides, confirmations, and active selection are preserved

#### Scenario: Delete the active profile
- **WHEN** the user deletes the active profile
- **THEN** the profile is removed and `default` becomes active

#### Scenario: Delete the default profile
- **WHEN** the user attempts to delete `default`
- **THEN** the action is rejected and no profile is removed

#### Scenario: Select a profile
- **WHEN** the user selects a profile
- **THEN** it becomes active and remains active after a restart

### Requirement: Profile persistence and migration
The system SHALL persist profiles as owner-only TOML files under the XDG configuration directory and SHALL persist the active profile in the global configuration. It SHALL migrate an existing version-1 configuration into a `default` profile without losing values. An unreadable or invalid profile SHALL be reported and SHALL NOT prevent startup.

#### Scenario: Restart restores the active profile
- **WHEN** the application restarts after selecting a profile
- **THEN** that profile is active and its region, languages, game information, advance mode, text reveal mode, and translation style are restored

#### Scenario: Migrate a version-1 configuration
- **WHEN** the application loads a configuration written before profiles existed
- **THEN** its region, languages, game information, advance mode, and setup confirmations become the `default` profile with the `neutral` translation style and the `typewriter` text reveal mode, and the global settings are preserved

#### Scenario: Corrupt active profile at startup
- **WHEN** the active profile cannot be read or parsed at startup
- **THEN** the application reports the problem, starts with `default`, and does not overwrite the unreadable file

#### Scenario: Invalid profile selected at runtime
- **WHEN** a profile fails validation while another profile is active
- **THEN** the previous profile stays active, the error is reported, and the application keeps running

#### Scenario: Owner-only storage
- **WHEN** a profile file and its directory are created
- **THEN** the file has mode `0600` and the directory has mode `0700`

### Requirement: Per-profile cutouts

The saved subtitle region of each profile SHALL include its cutouts. Switching profiles SHALL apply the active profile's base rectangle and cutouts together. Duplicating a profile SHALL copy its cutouts. A profile without a cutout list SHALL load with no cutouts; an invalid cutout list SHALL be ignored with a warning while the base region remains.

#### Scenario: Cutouts are per profile

- **WHEN** profile A has a cutout and profile B has none
- **THEN** switching between them applies each profile's own base region and cutouts

#### Scenario: Cutouts persist across restart

- **WHEN** the application restarts with an active profile that has cutouts
- **THEN** the same cutouts are applied

#### Scenario: Duplicate copies cutouts

- **WHEN** the user duplicates a profile with cutouts
- **THEN** the new profile has the same base region and cutouts

#### Scenario: Older profile has no cutouts

- **WHEN** a profile file written before cutouts existed is loaded
- **THEN** its base region is applied with no cutouts

#### Scenario: Invalid cutouts are ignored

- **WHEN** a profile's cutout list is invalid
- **THEN** the base region remains valid, no cutouts are applied, and the problem is reported

### Requirement: Per-profile setup state
The system SHALL keep region and language confirmation per profile while credential and OCR-model readiness remain global. A new profile SHALL start with unconfirmed region and languages; a duplicate SHALL inherit its source's confirmations.

#### Scenario: New profile setup
- **WHEN** a new profile is created while the global credential and OCR models are ready
- **THEN** the Setup page reports only the region and language pair as incomplete for that profile

#### Scenario: Duplicate inherits confirmation
- **WHEN** a complete profile is duplicated
- **THEN** the new profile's region and languages are confirmed

#### Scenario: Global credential
- **WHEN** a profile is active and the credential is configured globally
- **THEN** the profile does not need its own credential and the Setup page does not ask for it

#### Scenario: Switch to an incomplete profile
- **WHEN** the user selects a profile whose region or languages are unconfirmed
- **THEN** the pipeline stays idle, the overlay is hidden, and the missing setup items are reported; opening settings shows the Setup page

### Requirement: Atomic runtime profile switch
Selecting a profile SHALL apply its overrides through the running instance without restarting the application. The switch SHALL reset the active dialogue session, cancel work belonging to the previous session, hide the overlay, and continue with the new profile. The translation cache SHALL NOT be cleared. An invalid profile SHALL leave the previous profile active.

#### Scenario: Switch while running
- **WHEN** the user selects profile B while profile A is translating a line
- **THEN** the pipeline resets, B's region, languages, game information, advance mode, text reveal mode, static-content idle mode, and translation style apply, and the application does not restart

#### Scenario: In-flight result from the previous profile
- **WHEN** a translation requested under profile A arrives after switching to profile B
- **THEN** the result is discarded and is not displayed

#### Scenario: Cache survives the switch
- **WHEN** the user switches from A to B and later back to A and recognizes a line with the same context and style
- **THEN** the earlier translation is reused without a provider request

#### Scenario: Invalid profile at runtime
- **WHEN** the selected profile fails validation
- **THEN** the previous profile remains active and the error is reported

#### Scenario: Active profile is visible
- **WHEN** a profile is active
- **THEN** its name is visible in the tray and in the settings window

### Requirement: Launch-time profile activation
The system SHALL provide `overglot launch --profile <name> -- <command...>`. It SHALL activate the profile, ensure capture is running, and then execute the command. The wrapper SHALL wait for the application's replies to profile selection, resume, and capture requests, and SHALL treat capture as confirmed only when the reply reports capture started, restore started, or already active. It SHALL NOT execute the command when profile selection, resume, or capture fails or is not confirmed; those failures SHALL print an actionable error and exit non-zero. It SHALL start the application detached when no instance is running. An unknown profile SHALL fail before the command is executed; an application startup failure SHALL warn and still execute the command.

#### Scenario: Running instance
- **WHEN** `overglot launch --profile "Elden Ring" -- %command%` runs while an instance is active
- **THEN** the instance switches to the profile, resumes capture, and the game command is executed

#### Scenario: No running instance
- **WHEN** the launch wrapper runs with no active instance
- **THEN** it starts the application in a detached process, waits for the control channel, applies the profile, and executes the game

#### Scenario: Unknown profile
- **WHEN** the named profile does not exist
- **THEN** the wrapper prints the available profiles, exits non-zero, and does not execute the game

#### Scenario: Profile switch is rejected
- **WHEN** the running instance rejects the profile switch
- **THEN** the wrapper prints the error, exits non-zero, and does not execute the game

#### Scenario: Capture cannot be confirmed
- **WHEN** the profile switches but the capture request returns an error or no confirmation arrives
- **THEN** the wrapper prints the capture error, exits non-zero, and does not execute the game

#### Scenario: Resume cannot be applied
- **WHEN** the running instance does not confirm that the pipeline resumed
- **THEN** the wrapper prints the error, exits non-zero, and does not execute the game

#### Scenario: Application startup failure
- **WHEN** the application cannot be started
- **THEN** the wrapper prints a warning and still executes the game

#### Scenario: Detached lifetime
- **WHEN** the game exits
- **THEN** the application remains running instead of being terminated with the game's process group

#### Scenario: Command passthrough
- **WHEN** the game command contains arguments or environment variables
- **THEN** the wrapper passes them through unchanged

### Requirement: Profile selection entry points
The system SHALL let the user select a profile from the tray, the CLI, and the settings window. `overglot profiles` SHALL list profiles and mark the active one, and `overglot profile <name>` SHALL select a profile through a running instance. The settings window SHALL show the active profile.

#### Scenario: Tray selection
- **WHEN** the user selects a profile from the tray submenu
- **THEN** the profile becomes active and the submenu marks it

#### Scenario: CLI selection with a running instance
- **WHEN** `overglot profile "Elden Ring"` runs while an instance is active
- **THEN** the instance switches to that profile and the command exits successfully

#### Scenario: CLI selection without a running instance
- **WHEN** `overglot profile "Elden Ring"` runs with no active instance
- **THEN** the command reports that no instance is running and exits non-zero without creating one

#### Scenario: CLI listing
- **WHEN** `overglot profiles` runs
- **THEN** it prints the profile names and marks the active one

#### Scenario: Settings selection
- **WHEN** the user selects a profile in the settings window
- **THEN** the window reloads the active profile's values and the running instance applies the switch

### Requirement: Per-game subtitle text reveal
The system SHALL store an explicit subtitle text reveal mode per profile, `typewriter` or `instant`, defaulting to `typewriter` when absent, and SHALL derive the effective settle and growth waits from it. `instant` SHALL set both effective waits to zero; `typewriter` SHALL use the global settle and growth values. The system SHALL NOT infer or change the mode from observed timing.

#### Scenario: Instant profile
- **WHEN** the active profile's mode is `instant` and a complete line is recognized
- **THEN** the line is confirmed on the next pipeline tick without a settle wait, and a growing line receives no growth wait

#### Scenario: Typewriter profile
- **WHEN** the active profile's mode is `typewriter`
- **THEN** the effective settle and growth waits are the global configured values

#### Scenario: Missing mode
- **WHEN** a profile file has no text reveal mode
- **THEN** the profile uses `typewriter` and continues to use the global waits without error

#### Scenario: Duplicate and rename
- **WHEN** a profile is duplicated or renamed
- **THEN** the duplicate copies the mode and the renamed profile preserves it

#### Scenario: Profile switch
- **WHEN** the active profile changes from `typewriter` to `instant` or back
- **THEN** subsequent lines use the new effective waits without restarting the application

#### Scenario: Explicit mode
- **WHEN** observed OCR timing suggests a different reveal style
- **THEN** the pipeline keeps the configured mode

### Requirement: Per-game static-content idle mode
The system SHALL store an explicit static-content idle mode per profile, defaulting to off when absent, and SHALL apply it to the running pipeline on profile switch without a restart. The system SHALL NOT infer or change the mode from observed content.

#### Scenario: Missing mode
- **WHEN** a profile file has no static-content idle mode
- **THEN** the profile uses off and continues without error

#### Scenario: Profile switch
- **WHEN** the active profile changes from idle-off to idle-on or back
- **THEN** the running pipeline uses the new mode without restarting the application

#### Scenario: Duplicate and rename
- **WHEN** a profile is duplicated or renamed
- **THEN** the duplicate copies the mode and the renamed profile preserves it

#### Scenario: Restart restores the mode
- **WHEN** the application restarts after the mode was saved in the active profile
- **THEN** that saved mode is restored

#### Scenario: Explicit mode
- **WHEN** observed content stability suggests a different mode
- **THEN** the pipeline keeps the configured mode

### Requirement: Per-game OCR filter patterns
The system SHALL store an ordered list of regular expressions in each game profile, defaulting to an empty list when absent. The list SHALL be applied to recognized text before translation and SHALL change with the active profile. Duplicating a profile SHALL copy its list, and renaming or reselecting a profile SHALL preserve it. The global configuration SHALL keep the value used as the default when creating a new profile.

#### Scenario: Different filters per profile
- **WHEN** profile A filters vehicle plates and profile B filters a HUD label
- **THEN** each profile keeps its own list and switching profiles applies the corresponding filters

#### Scenario: Profile without filters
- **WHEN** a profile file has no filter list
- **THEN** the profile uses an empty list and recognition behaves as before

#### Scenario: Duplicate copies filters
- **WHEN** the user duplicates a profile with filter expressions
- **THEN** the new profile has the same expressions and the source profile is unchanged

#### Scenario: Rename preserves filters
- **WHEN** the user renames a profile
- **THEN** its filter expressions and active selection are preserved

#### Scenario: New profile default
- **WHEN** the user creates a profile without duplicating another
- **THEN** its filter list starts from the global default, which is empty unless configured otherwise

#### Scenario: Profile switch resets the session with new filters
- **WHEN** the active profile changes while capture is running
- **THEN** the new profile's filter list applies to subsequent recognitions in the new session

### Requirement: Per-profile overlay positioning
The system SHALL store placement mode, gap, and optional manual coordinates in each profile. A profile without an `[overlay]` positioning block SHALL use the global `overlay.placement` and `overlay.gap_px` defaults until its positioning is edited. Manual coordinates SHALL be logical output pixels and SHALL be preserved across duplication, rename, restart, and profile switch; invalid values SHALL fall back with a warning.

#### Scenario: Missing positioning block
- **WHEN** an existing profile file has no `[overlay]` positioning block
- **THEN** the profile uses the global placement and gap defaults without an error and keeps them until positioning is edited

#### Scenario: Position persists
- **WHEN** the user saves a manual position in the active profile
- **THEN** the mode, gap, and coordinates are written to that profile's TOML and restored after restart

#### Scenario: Duplicate copies the position
- **WHEN** the user duplicates a profile
- **THEN** the duplicate has the same placement mode, gap, and manual coordinates as the source

#### Scenario: Rename preserves the position
- **WHEN** the user renames a profile
- **THEN** its placement mode, gap, and manual coordinates are unchanged

#### Scenario: Profile switch applies the position
- **WHEN** the active profile changes
- **THEN** the new profile's placement mode, gap, and manual coordinates apply to the visible overlay without restarting the application

#### Scenario: Manual mode without coordinates
- **WHEN** a profile file selects `manual` placement but has no valid `manual_x`/`manual_y` pair
- **THEN** the system reports a configuration warning and uses `below` placement for that profile

#### Scenario: Invalid coordinates
- **WHEN** a profile file contains negative, non-finite, or out-of-range manual coordinates
- **THEN** the system reports the invalid values, drops the manual position, and keeps the rest of the profile usable

#### Scenario: New profile gets global defaults
- **WHEN** a new profile is created while the global configuration has a non-default `below`/`above` placement or gap
- **THEN** the new profile starts with that placement and gap and no manual coordinates

#### Scenario: Older profile files remain readable
- **WHEN** a profile written before positioning existed is loaded
- **THEN** it loads without error and uses the global positioning defaults until the user changes its position

### Requirement: Clearing a profile overlay position override
The system SHALL let the user clear the active profile's stored overlay position. Clearing SHALL remove that profile's placement mode, gap, and manual coordinates so the profile follows the global `overlay.placement` and `overlay.gap_px` defaults; every other profile field and every other profile SHALL remain unchanged.

#### Scenario: Clear falls back to global defaults
- **WHEN** the user clears the active profile's overlay position
- **THEN** the profile no longer stores a placement mode, gap, or manual coordinates, and the merged configuration uses the global defaults

#### Scenario: Restart keeps the inherited position
- **WHEN** the application restarts after a profile's position override was cleared
- **THEN** that profile still follows the global placement and gap

#### Scenario: Global changes apply after clearing
- **WHEN** the global placement or gap changes after a profile's override was cleared
- **THEN** the profile uses the new global values without another settings change

#### Scenario: Other profile fields are preserved
- **WHEN** a profile's overlay position is cleared
- **THEN** its language pair, region, style, dialogue settings, filters, and setup state are unchanged

#### Scenario: Other profiles are unaffected
- **WHEN** one profile's overlay position is cleared
- **THEN** every other profile keeps its own stored position

#### Scenario: Manual coordinates are removed
- **WHEN** a profile with a manual position clears its override
- **THEN** those coordinates are no longer available for that profile until a new position is placed or saved

### Requirement: Per-game in-place line grouping

The system SHALL store the in-place line grouping mode in each profile as `overlay.in_place_grouping`. A profile without the field SHALL use the global value, and the global default SHALL be `background`. The stored mode SHALL apply on profile switch without a restart, survive duplication, rename, and restart, and fall back with a warning when invalid.

#### Scenario: Missing field uses the global value

- **WHEN** the active profile has no stored grouping mode
- **THEN** the effective configuration uses the global `overlay.in_place_grouping` value

#### Scenario: Profile switch applies the mode

- **WHEN** profile A uses `nearby` and profile B uses `background`
- **THEN** switching profiles applies the selected mode to the running pipeline without restarting the application

#### Scenario: Duplicate copies the mode

- **WHEN** the user duplicates a profile
- **THEN** the duplicate stores the same grouping mode as its source

#### Scenario: Rename preserves the mode

- **WHEN** the user renames a profile
- **THEN** its grouping mode is unchanged

#### Scenario: Restart restores the mode

- **WHEN** the application restarts after the mode was saved in the active profile
- **THEN** that saved mode is restored

#### Scenario: New profile starts from the global value

- **WHEN** the user creates a profile without duplicating another
- **THEN** it starts with the global grouping value and does not inherit the previous profile's grouping mode

#### Scenario: Invalid stored value

- **WHEN** a profile contains a grouping mode the application does not recognize
- **THEN** the application uses `background` with a warning and keeps the other profile fields unchanged

### Requirement: Per-profile overlay display mode

Each profile SHALL store an overlay display mode of `panel` or `in_place`. A profile
without a mode SHALL use `panel`. The mode SHALL be independent of the optional overlay
position override: setting or clearing a position SHALL NOT change the mode. The mode
SHALL apply on profile switch and launch, be copied on duplicate, and be preserved on
rename.

#### Scenario: Mode persists

- **WHEN** the user selects in-place mode for a profile
- **THEN** the mode is stored in that profile
- **AND** reloading the profile restores in-place mode

#### Scenario: Legacy profile defaults to panel

- **WHEN** an existing profile has no stored overlay mode
- **THEN** it uses panel mode
- **AND** no migration error is reported

#### Scenario: Mode is independent of position

- **WHEN** the user sets or clears a profile's overlay position override
- **THEN** the profile's display mode is unchanged

#### Scenario: Profile switch applies mode

- **WHEN** the active profile changes
- **THEN** the overlay uses the new profile's display mode
- **AND** content from the previous mode is cleared before new content is shown

#### Scenario: Duplicate and rename

- **WHEN** a profile is duplicated
- **THEN** the duplicate has the same display mode
- **WHEN** a profile is renamed
- **THEN** its display mode is preserved

#### Scenario: Invalid mode

- **WHEN** a stored mode is not `panel` or `in_place`
- **THEN** the profile uses panel mode
- **AND** the invalid value is reported without preventing startup

### Requirement: Per-game OCR contrast mode
The system SHALL store a boolean OCR contrast-enhancement mode in each game profile, defaulting to off when absent. Enabling it SHALL apply grayscale contrast normalization to that profile's OCR input; disabling it SHALL leave the captured frame unchanged. The mode SHALL apply on profile switch without restarting, survive duplication, rename, and restart, and SHALL NOT change the global OCR engine tuning.

#### Scenario: Missing field defaults to off
- **WHEN** an existing profile file has no OCR contrast field
- **THEN** the profile uses raw OCR input and reports no error

#### Scenario: Profile switch applies the mode
- **WHEN** profile A enables OCR contrast and profile B disables it
- **THEN** switching profiles changes the OCR input preprocessing without restarting the application

#### Scenario: Duplicate and rename
- **WHEN** a profile with OCR contrast enabled is duplicated or renamed
- **THEN** the contrast mode is preserved

#### Scenario: Restart restores the mode
- **WHEN** the application restarts after OCR contrast was saved in the active profile
- **THEN** the saved mode is restored

#### Scenario: Global tuning is unchanged
- **WHEN** a profile enables OCR contrast
- **THEN** the global OCR confidence, minimum character count, thread count, and detector side limit remain unchanged

#### Scenario: New profile starts from the global default
- **WHEN** the user creates a profile without duplicating another
- **THEN** it starts with the global OCR contrast default and does not inherit the previous profile's mode
