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
