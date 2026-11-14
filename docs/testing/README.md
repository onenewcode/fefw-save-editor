# Testing Architecture & Verification Specification

The project employs a dual-tier testing architecture separating fast headless domain invariants from zero-invasive presentation verification.

## 1. Dual-Tier Testing Strategy

| Tier | Scope | Paradigm | Execution |
| :--- | :--- | :--- | :--- |
| **Tier 1: Domain Kernel** | AST invariants, 24-bit pointers, CQRS commands, Memento symmetry | SolidCraft (In-memory consistency) | Headless Rust unit/integration tests in `crates/fefw-core` and `crates/fefw-assets` |
| **Tier 2: Presentation Probe** | Process lifecycle, window discovery, pointer navigation, visual audits | Magpie (Zero-invasive observation) | External black-box Python probe operating on stock production binaries |

## 2. Core Architectural Principles

- **Zero Binary Instrumentation**: Production binaries (`crates/fefw-ui`) contain no test hooks, mock backdoors, or IPC debug servers. The artifact under test is identical to release builds.
- **Pure Pointer-Driven Interaction**: All GUI navigation is strictly click- and gesture-driven via explicit buttons, filter pills, and segmented selectors.
- **Automated Visual Rationality**: Captured frames are audited against NSH design standards, WCAG 2.1 AAA contrast ($\ge 4.5:1$), layout edge density, and paint starvation heuristics.
- **CI-Decoupled Verification**: Desktop UI probe runs are decoupled from mandatory pull request checks, executing on-demand locally or in offline verification sandboxes.

## 3. 10-Phase Domain Feature Verification Model

The presentation audit systematically traverses and verifies all domain capabilities across 10 sequential phases:

| Phase | Domain Scope | Verified Capabilities |
| :--- | :--- | :--- |
| **01** | **Workbench Session** | Window branding, active slot badges, and loaded save identity. |
| **02** | **File Navigation** | Multi-slot discovery, sequential slot switching (`◀` / `▶`), and status line tracking. |
| **03** | **Units Studio** | Roster list navigation, character detail views, attribute mutations, and dirty flag state. |
| **04** | **Convoy Warehouse** | 1,329-slot storage item tables, Nucleo fuzzy search, and item category filter pills. |
| **05** | **Economy & Rules** | Treasury balances (Gold, Renown, Karma), game presets, and difficulty settings. |
| **06** | **Flag Registry** | Dynamic flag maps, category taxonomy prefixes, fuzzy filtering, and boolean state toggles. |
| **07** | **Support Matrix** | 2,628 character relationship pairs, derived rank badges, and dialogue milestones. |
| **08** | **CQRS Mementos** | Command execution reversibility, bidirectional undo/redo stack symmetry, and dirty state rollback. |
| **09** | **Settings & Theme** | Modal dialog lifecycle, Light/Dark appearance theme switching, and runtime UI localization packs. |
| **10** | **Atomic Persistence** | Safe file close confirmation, in-place atomic `.tmp` + rename writes, and session cleanup. |

## 4. Subsystem Specifications

- [Cross-Platform Driver](cross-platform-driver.md): OS window discovery, framebuffer capture, and synthetic pointer injection mechanisms across Linux, Windows, macOS, and mock environments.
- [Visual Oracle](visual-oracle.md): Multi-dimensional quality metrics, contrast ratios, heuristic scoring equations, and transition invariants.
