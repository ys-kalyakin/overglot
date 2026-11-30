# documentation-site Specification

## Purpose
Publishes a complete English and Russian user guide on GitHub Pages with
language and theme selection, and gives the repository README matching language
entry points.

## Requirements

### Requirement: Bilingual user guide

The project SHALL publish a user guide in English and Russian that covers the
same pages in the same order, and each language SHALL reflect current
user-visible behavior. Internal spike reports, benchmarks, and implementation
notes SHALL NOT be published as part of the user guide.

#### Scenario: Page parity

- **WHEN** the documentation parity check compares the English and Russian
  summaries
- **THEN** every English page has a Russian counterpart at the same path and in
  the same order

#### Scenario: Behavior changes

- **WHEN** a user-visible application behavior changes
- **THEN** the pages describing it are updated in both languages in the same
  change

#### Scenario: Internal notes excluded

- **WHEN** the documentation site is built
- **THEN** the published output contains only user-guide pages and their assets,
  not spike reports, benchmark logs, or implementation notes

### Requirement: Documentation site publication

The project SHALL build both language books with a pinned mdBook version and
publish them to the project's GitHub Pages site when the default branch changes
documentation sources, README files, or the docs workflow. Pull requests SHALL
build both books without deploying, and a failed build SHALL leave the published
site unchanged.

#### Scenario: Deploy from the default branch

- **WHEN** a change to the documentation sources is pushed to the default branch
- **THEN** both books are built and the resulting site is deployed to GitHub
  Pages

#### Scenario: Pull request validation

- **WHEN** a pull request changes documentation sources or the docs workflow
- **THEN** both books are built and the workflow fails if either build fails,
  without deploying

#### Scenario: Failed build keeps the site

- **WHEN** the documentation build fails
- **THEN** the workflow does not deploy and the previously published site
  remains available

#### Scenario: Pinned builder

- **WHEN** the documentation workflow installs mdBook
- **THEN** it uses the exact version pinned in the workflow

### Requirement: Language selection

Every published guide page SHALL offer a language selector that opens the same
page in the other language. The site root SHALL open the last selected language,
otherwise the browser language when it is Russian or English, otherwise English.
A selection SHALL persist across pages and visits.

#### Scenario: Switch language on a deep page

- **WHEN** a reader on the Russian troubleshooting page selects English
- **THEN** the English troubleshooting page opens at the corresponding path

#### Scenario: Stored preference at the site root

- **WHEN** a reader who previously chose Russian opens the site root
- **THEN** the Russian guide opens

#### Scenario: Browser language at the site root

- **WHEN** a first-time reader with a Russian browser language opens the site
  root
- **THEN** the Russian guide opens

#### Scenario: Unsupported browser language

- **WHEN** a first-time reader whose browser language is neither Russian nor
  English opens the site root
- **THEN** the English guide opens

### Requirement: Theme selection

Every guide page SHALL provide mdBook's theme picker with light and dark
choices. A selected theme SHALL apply immediately, persist across pages and
visits, and the site SHALL open with a dark theme by default.

#### Scenario: Switch theme

- **WHEN** a reader selects a different theme in the theme picker
- **THEN** the page immediately renders with that theme

#### Scenario: Persisted theme

- **WHEN** a reader returns to the guide after selecting a theme
- **THEN** the previously selected theme is used

#### Scenario: Dark default

- **WHEN** a first-time reader opens any guide page
- **THEN** the page uses the configured dark theme

### Requirement: README language variants

The repository SHALL provide an English `README.md` and a Russian
`README.ru.md` with equivalent content. Each SHALL link to the other at the top
and to the published guide, and the English file SHALL be the default GitHub
landing page. Installation, requirements, privacy, and license statements SHALL
match between them.

#### Scenario: Default landing page

- **WHEN** a visitor opens the repository on GitHub
- **THEN** the English README is shown

#### Scenario: Switch to Russian

- **WHEN** a reader selects Russian at the top of the English README
- **THEN** `README.ru.md` opens

#### Scenario: Equivalent facts and links

- **WHEN** the two README files are compared
- **THEN** both list the same requirements, installation steps, privacy
  boundary, license, and links to the documentation site
