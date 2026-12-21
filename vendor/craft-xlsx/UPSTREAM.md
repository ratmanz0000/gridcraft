# Source and local changes

This local copy of [craft-xlsx](https://github.com/storytold/craft-libs/tree/d525cf04982a102cd219b437c96f4823b831d436/crates/xlsx) uses the same base revision as the other Craft libraries in GridCraft. The dual license is included in LICENSE-MIT and LICENSE-APACHE.

The worksheet fast path and its tests are from [storytold/craft-libs PR 7389](https://github.com/storytold/craft-libs/pull/7389), head `3290207ff31315b77ba1fc090650d81a338fa915`. The patch adds src/fast_rows.rs and changes src/lib.rs, src/package.rs and src/sheet.rs. The package manifest adds memchr and quick-xml as in the PR. Workspace defaults and sibling dependencies are explicit here to keep the package usable outside its upstream workspace. Publishing this local variant is disabled.

When the upstream fast path is included in GridCraft's pinned Craft revision, switch back to the shared dependency and remove this copy after checking compatibility.
