# Architecture

One core, four backends over it. `crates/panel-kit-core` is the abstract
base: every backend implements that shared shape rather than inventing
parallel semantics. `tools/layering-check` fails the build when this file
is violated.

## Invariants

1. **One state owner.** Core owns semantic data, layout state, geometry
   math, and every transition (the reducer). Backends hold no parallel
   copies of widget state.
2. **One input vocabulary.** Platform events are translated at the backend
   boundary into core `WorkspaceEvent`s; backend event types never cross
   it.
3. **One frame.** Core emits renderer-neutral projection records; backends
   paint them (DOM, terminal cells, quads). Units (`CssPx`/`Cells`) travel
   through viewports and metrics, not through frame records; pixel hosts
   convert cells via `crates/panel-kit-core/src/spec/logical_px.rs`.
4. **One persistence contract.** The contract is
   `crates/panel-kit-core/src/persist.rs`; backends own byte transport
   only (localStorage / JSON file / KV).
5. **One host-binding contract.** Host integration is specified in
   `crates/panel-kit-core/src/spec/component.rs`; a host embedding is an
   instance of it, never a second ABI.
6. **Model/painter split.** `crates/panel-kit-core/src/widgets/<widget>/`
   holds each widget's model and pure calculations; backends paint. A
   backend must not recompute what core already computes.

## Dependency direction

| crate | panel-kit dependencies |
| --- | --- |
| panel-kit-core | — |
| panel-kit-grammar | core |
| panel-kit-graph-layout | core |
| panel-kit (web, root) | core, grammar |
| panel-kit-tui | core |
| panel-kit-bevy | core, graph-layout |
| panel-kit-bb (browser-terminal host, once landed) | core, web |

Examples are canaries and may use any backend stack.
`crates/beamterm-renderer` is a workspace-excluded patched crates.io copy.

## Platform-type boundaries

Platform identifiers live only inside the trees that own them; the exact
table is `tools/layering-check/tests/layering.rs`. Notable points: the TUI
reaches `web_sys` through beamterm (browser-cell rendering), and the web
backend's opt-in `bevy` embedding feature (`src/bevy.rs`) is the one
`bevy::` site outside the bevy crate.

## Adding a backend

Write the input adapter (platform events → core `WorkspaceEvent`), a
persistence transport over the core contract, and painters for the
projection records. Register the crate in the DAG table above and its
platform identifiers in `tools/layering-check/tests/layering.rs`.
