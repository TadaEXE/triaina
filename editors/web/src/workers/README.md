# Browser workers

Start with one worker owning the Wasm workspace, analysis and simulations.
Exchange versioned document updates, LSP messages and bounded simulation batches
with the UI. Keep persistence and graph layout in the browser. Serve all assets
statically. No server transport is required.
