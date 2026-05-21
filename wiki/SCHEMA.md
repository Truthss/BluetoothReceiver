# Wiki Schema

## Project
BluetoothReceiver

## Domain
Project knowledge wiki for BluetoothReceiver

## Conventions
- File names: lowercase, hyphens, no spaces
- Use `[[wikilinks]]` for cross-references between wiki pages
- Every new or materially updated page must be added to `index.md`
- Every wiki action must be appended to `log.md`
- Prefer repo-relative paths in `sources:` frontmatter values
- Prefer updating an existing page over creating a duplicate

## Page Frontmatter
```yaml
---
title: Page Title
created: YYYY-MM-DD
updated: YYYY-MM-DD
type: module | feature | decision | runbook | query
tags: [tag-a, tag-b]
sources: [src/example.ts, docs/example.md]
status: active | draft | deprecated
---
```

## Page Thresholds
- Create a new page when the topic is durable, repo-relevant, and worth revisiting
- Update an existing page when the new evidence fits an existing module, feature, or decision
- Avoid one-page-per-function or one-page-per-ticket sprawl
- Split pages when they become hard to scan or exceed roughly 200 lines

## Sections
- `modules/`: code-area ownership, responsibilities, dependencies, entry points
- `features/`: behavior, workflows, constraints, user-visible effects
- `decisions/`: trade-offs, alternatives, migrations, architecture choices
- `runbooks/`: repeatable procedures, debugging steps, rollouts, recovery
- `queries/`: saved investigations or non-trivial answers
- `sources/`: evidence notes from code, docs, tickets, or external references
