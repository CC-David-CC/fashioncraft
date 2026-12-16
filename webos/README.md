# FashionCraft browser workspace

The WebOS app uses FashionCraft's Rust garment editor transactions, native JSON
templates, and CPU VBD/OGC solver. Its dedicated browser worker owns the loaded
garment and solver state. The pattern board shows rest geometry. The drape pane
shows simulated mesh positions around the bundled MakeHuman mannequin.

Use Open, Save, and Save as through WebOS Files. A new garment saves as a
native fitting project with its current drape and a relative OBJ avatar in the
same folder. The filename includes the avatar content digest. Keep both files
together when moving a project. Open avatar OBJ loads a replacement body.
Export drape OBJ writes the current simulated positions as a separate mesh.

FashionCraft also opens legacy garment templates. An in-place save keeps the
template format. Save as creates a fitting project with the drape and avatar.
Scenes with rigged avatars, image assets, animations or props need the native
editor. The starting T-shirt and dress use a coarser mesh for CPU stepping.

Build the source using the repository lock and wasm-bindgen 0.2.129.

```sh
cargo build --locked --no-default-features --features web --target wasm32-unknown-unknown --lib --release -j 2
wasm-bindgen --target web --no-typescript --out-dir /path/to/wasm --out-name fashioncraft /path/to/target/wasm32-unknown-unknown/release/fashioncraft.wasm
python3 webos/package.py /path/to/wasm /path/to/new-site
```

Pass the receipt-bound package to the WebOS builder using
`--fashioncraft-site /path/to/new-site`. The package includes the app license
and the MakeHuman asset notices.

The WebOS adapter derives from the MIT-licensed ClothCraft adapter at a0f883f733db0308caa1fa957206482213b6b77d. It links the FashionCraft engine in this checkout.

## Workspace checks

After packaging, run the following with Node 24 from the repository root.

```sh
node webos/check-workspace.mjs /path/to/new-site
```

This runs the packaged worker and WebAssembly engine offline with lightweight
DOM and Files substitutes. It checks contour selection, rejected edits, seam
messages, undo and redo, a deeper neckline, mesh export, saving a linked pair,
reopening, simulation progress and recovery from a missing avatar.

For a browser check, launch the T-shirt and click point 9 on the front panel.
Try moving its Y coordinate from 660 to 705 mm. Check that the mismatched
seam is explained in millimetres and the field returns to 660. Change points
2 and 3 to Y 95 mm, undo and redo the last move, then step the solver.
Save, export the cloth mesh and reopen the project from Files. Tile beside
Files, expand Linked avatar, and verify the number and file path remain
readable. Rotate, step, maximize, save and reopen. Repeat on hardware and
software renderers. A short step check does not measure sustained frame rate.
