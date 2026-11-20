# FEFW Save Editor

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

## Product Purpose

A native desktop editor for Fire Emblem: Fortune's Weave save directories. Users edit
characters, inventory, economy, supports and events, review changes, and save the directory.
This task replaces the application toolbar's interaction and information hierarchy.

## Users and Operating Context

Inferred from the implemented application: players opening a local game save directory and
moving between several save slots. Supported desktop targets are macOS, Windows and Linux.
The interface and game catalog support English, Simplified Chinese and Japanese.

## Capabilities and Constraints

- A workspace is a directory; the current slot is one document within it.
- Saving persists changed documents and creates a version in the directory's history.
- Field input stays a draft until explicitly confirmed. Switching slots retains drafts.
- The root Global file is protected from editing and export.
- Atomic writes, original backups, and the core/application dependency boundaries remain required.
- NSH provides native components. Colors use semantic adaptive tokens and meet WCAG AAA.

## Product Principles

- Identify the object and scope before presenting its actions.
- Keep directory commands separate from current-slot editing.
- Keep unsaved work visible across navigation and failed operations.
- Make frequent tasks accessible to pointer and keyboard users.

## Evidence on Hand

The supplied toolbar screenshot, implemented workspace and persistence APIs, synthetic save
fixtures, and headless interaction/layout tests. Audience details beyond these remain inferred.
