# Archived assembly paths

New applications use [uzor-framework](../../uzor-framework/src/lib.rs). The active [widget library](../src/ui/widgets/mod.rs) supplies paint, measure, input registration, interaction, assets and reusable states. Window, focus, layout, panel routing, input dispatch and cadence belong to the framework.

This archive is outside `src`, the Cargo workspace members and the published package. All three archived crates moved together from the old root archive. Their old manifests preserve historical references and have no runnable targets in the active workspace. Do not copy their render loops or restore their removed managers when adding controls.

| Historical entry | Historical source | Current route |
| --- | --- | --- |
| L1 coordinator demo | [coord](./uzor-examples/src/l1/coord.rs) | [Framework widget bindings](../../uzor-framework/src/widgets/) and [input primitives](../src/input/mod.rs) |
| L2 context launcher | [launcher](./uzor-examples/src/l2/launcher.rs) | [App and handle](../../uzor-framework/src/handle/app.rs) with the [typed state registry](../src/app_context/mod.rs) |
| L3 layout demo | [dashboard](./uzor-examples/src/l3/dashboard.rs) | [Framework engines](../../uzor-framework/src/engine/) over [layout primitives](../src/layout/mod.rs) |
| Old desktop host | [uzor-desktop](./uzor-desktop/) | [Host adapters](../../uzor-framework/src/host/) |
| Old agent API | [uzor-agent-api](./uzor-agent-api/) | [Opt-in automation](../../uzor-framework/src/automation.rs) and [uzor-dev](../../uzor-devtools/README.md) |

Commit `38d227f7` removed the L2/L3 registration helpers, `LayoutManager`, `ContextManager` and the old app facade. L1 registration is still used by the framework. For instance, [button](../../uzor-framework/src/widgets/button.rs), [composites](../../uzor-framework/src/widgets/composites.rs) and [tray menu](../../uzor-framework/src/host/native/tray_menu.rs) call it. Keep those live paths and public type identities available to consumers. The [current examples](../../uzor-examples/src/lib.rs) are a separate tree.

Retire a live path only after identifying its replacement, verifying imports and feature combinations, and testing focus, pointer routing and keyboard input against both the framework and downstream applications. Keep historical cargo manifests out of active members and public releases.
