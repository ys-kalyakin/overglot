# Spec Delta

## ADDED Requirements

### Requirement: Readable settings typography
The settings window SHALL render body and button text at no less than 15 logical pixels, helper and caption text at no less than 13 logical pixels, and numeric readouts at no less than 14 logical pixels at the default UI scale. Text SHALL NOT be clipped by its control at those sizes.

#### Scenario: Body and helper text sizes
- **WHEN** the settings window opens at the default UI scale
- **THEN** body and button labels are at least 15 logical pixels tall, helper text is at least 13 logical pixels, and numeric readouts are at least 14 logical pixels

#### Scenario: No clipped labels
- **WHEN** a page shows labels, help text, or numeric values at the increased sizes
- **THEN** each label is fully visible inside its row without vertical or horizontal clipping

### Requirement: Comfortable control sizing
The settings window SHALL provide an interaction height of at least 32 logical pixels for buttons, text fields, combo boxes, and sliders, and SHALL use spacing and card padding that keep adjacent controls visually separated at the increased text sizes.

#### Scenario: Widgets are easy to target
- **WHEN** the user interacts with a settings page
- **THEN** buttons, text fields, combo boxes, and slider tracks expose at least 32 logical pixels of vertical interaction area

#### Scenario: Controls do not crowd each other
- **WHEN** a card contains multiple rows of controls
- **THEN** consecutive rows and widgets remain visually separated and no label touches the next control

### Requirement: Larger default window
The settings window SHALL open with an inner size of at least 1200 by 840 logical pixels and SHALL remain usable when resized down to its minimum size without horizontal scrolling.

#### Scenario: Default opening size
- **WHEN** the user opens the settings window
- **THEN** the initial inner size is at least 1200 by 840 logical pixels

#### Scenario: Minimum size
- **WHEN** the user narrows the settings window to its minimum size
- **THEN** navigation stays usable, content remains reachable with vertical scrolling, and no horizontal scrollbar appears

### Requirement: Non-overlapping vertical scrollbar
The settings window SHALL use a vertical scrollbar that reserves its own layout space instead of floating over the content. A visible gap SHALL separate the content edge from the scrollbar, and no label, control, or numeric value SHALL be painted underneath the bar.

#### Scenario: Right-aligned values stay visible
- **WHEN** a scrollable settings page shows a right-aligned numeric readout or value row
- **THEN** the full value is visible and at least 4 logical pixels separate it from the scrollbar

#### Scenario: Overlay inspector scrolling
- **WHEN** the Overlay page uses its two-column layout and the inspector scrolls
- **THEN** slider readouts and other right-aligned values in the inspector are not covered by the scrollbar

#### Scenario: Scrollbar visibility toggles
- **WHEN** page content grows enough to show the vertical scrollbar or shrinks enough to hide it
- **THEN** the content reflows without any value becoming obscured or clipped
