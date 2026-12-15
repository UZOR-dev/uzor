# Northern line

An interactive deck over an illustrative six-row worksheet. There are no customer records. The native `atelier line` and browser `line.html` hosts both run [Show](mod.rs). See the [build recipe](../../../catalog/README.md).

## Interaction

- Choose a stop to position a still train. Click the train or press Play to travel from that stop. Pause keeps the exact position. The space bar toggles playback. Playing at the last stop restarts the trip. The number of lit windows reflects occupancy out of 360 seats.
- Open the calculations. Select a numeric cell to switch the chart column. Select a mark to return to the same worksheet address. Change chart style without re-reading the worksheet. Left and right switch slides. Up and down change rows.
- On the passengers slide, row 3, column A, replace 75 with 85. The load becomes 172 at that stop. The following three rows change as well. Total revenue moves from 114650 to 122450. Undo restores 114650.
- Select E3 on the revenue slide. Its C3 button opens the passenger count. The A3 button takes you to the original input. For an editable cell the links point to affected results. These links query the calculation graph.
- Click the value in the editor to open a calculator seeded with the cell value. Enter `+10` and apply. Direct typing of a digit replaces the seed. One successful commit is one undo step. Capacity, drop-off counts and positive fares are checked before committing. An invalid expression stays in the editor.
- Toggle the presentation switch to keep navigation and hide editing controls. Returning to interactive mode keeps the workbook. The switch is a view policy. It does not create an image or export a slide deck.

## Reuse

[Presentation](../../../uzor-office/src/presentation.rs) keeps a live object document and named table/chart pairs per slide. Copies own their placements and bindings. The host keeps the underlying sheet. A serialized presentation retains references and geometry. Persist the workbook alongside it for durable edits. Legacy slides with text and image handles still load.

[Link](../../../uzor-office/src/presentation/link.rs) validates the source sheet and row interval on each resolution. Different charts may use the same table. `Presentation::targets` yields all eligible views in deck order. This example uses the first match as the detail view. `Sheet::precedents` and `Sheet::dependents` expose the current calculation graph. Selection stays in host state, independent of stored geometry.

The same typed `Action` values drive `Show::activate`, keyboard commands and pointer targets in `Show::hits`. The headless tests use those rectangles. [Browser checks](check.cjs) exercise real keyboard, mouse, touchscreen, pause and undo in the offline package. The application does not start a remote control service.
