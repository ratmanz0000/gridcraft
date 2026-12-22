# GridCraft Extreme 0.20.0-extreme.3

## Extreme 3

This preview integrates grouped sheet edits, row sizing with the rendering font, an expanded colour picker and tab menus. Thanks to DrM7md for [#1927](https://github.com/storytold/gridcraft/pull/1927), [#1928](https://github.com/storytold/gridcraft/pull/1928), [#1988](https://github.com/storytold/gridcraft/pull/1988), [#1989](https://github.com/storytold/gridcraft/pull/1989) and the [Format Cells layout](https://github.com/storytold/gridcraft/pull/1991). The existing drag behaviour matches [#1993](https://github.com/storytold/gridcraft/pull/1993).

## Background

This independent fork is based on [GridCraft 894b418b](https://github.com/storytold/gridcraft/commit/894b418bf24f4366c83e35a964567c876cfe6df1). The links below credit the upstream proposals and their authors. The implementation combines local work with adaptations and does not track those branches verbatim.

## Desktop

- [Font width](https://github.com/storytold/gridcraft/pull/5119), [baseline metrics](https://github.com/storytold/gridcraft/pull/3303) and [dark theme](https://github.com/storytold/gridcraft/pull/1511) inform cell rendering.
- [Print preview](https://github.com/storytold/gridcraft/pull/5558) includes cell fills, borders and gridlines alongside local page fitting, margin presets and draggable guides.
- [Wildcard search](https://github.com/storytold/gridcraft/pull/5414), [grouped dates](https://github.com/storytold/gridcraft/pull/1509) and [row counts](https://github.com/storytold/gridcraft/pull/1737) complement [virtual scrolling](https://github.com/storytold/gridcraft/pull/5674) and [localized filters](https://github.com/storytold/gridcraft/pull/5669). Date groups operate on the existing individual values. Time hierarchies and XLSX dateGroupItem import are outside this change.
- [Text to Columns](https://github.com/storytold/gridcraft/pull/2091) shares splitting rules with an eight-row preview. Break positions are character offsets.

## Performance and limits

- [Large imports](https://github.com/storytold/gridcraft/pull/1742) and [formula storage](https://github.com/storytold/gridcraft/pull/4567). Reading a file from disk is synchronous. For ordinary desktop XLSX files of at least 1 MiB the first available worker prepares the workbook and dependency graph. Additional concurrent opens may run synchronously. Eligible books with at least 10,000 formulas can show saved values while recalculation runs. Saving can wait for it.
- [Range reuse](https://github.com/storytold/gridcraft/pull/3364) and [calculation levels](https://github.com/storytold/gridcraft/pull/2319). The native scheduler handles eligible independent numeric expressions in bounded batches on up to four threads. Complex formulas retain the existing evaluator. [Scaling work](https://github.com/storytold/gridcraft/pull/208) was reviewed for context.
- [Visibility-dependent recalculation](https://github.com/storytold/gridcraft/pull/4569) informed the filter changes. Manual and iterative models can still require a full calculation.

### Experimental calculation paths

- Consecutive copies of simple same-row arithmetic can use two temporary numeric vectors in native parallel calculation. The workbook storage format stays unchanged. No Arrow runtime is required.
- SUM and AVERAGE can share expanding ranges within a pass. The cache keeps the final addend separate to preserve rounding. A new calculation starts with an empty cache and uses the existing dependency graph to select affected cells.
- Exact horizontal and vertical table searches use separate indexes. Approximate matches and wildcard searches keep their existing rules.
- Pause in the status bar cancels background calculation after opening at the next checkpoint. Saved values can remain stale. Resume starts a fresh pass with current edits. Saving also requires fresh results and can block.

The Windows application uses a separate Extreme settings subfolder. The upstream automatic updater is disabled. Check for Updates opens the fork's release page. The executable includes license notices in the About dialog. The binary is distributed unsigned. Keep backups when trying the preview.
