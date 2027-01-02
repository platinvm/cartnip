# cartnip explorer

A web page that looks inside Game Boy, GBA, DS and 3DS ROMs with cartnip, compiled to WebAssembly. The ROM is read
on the device, a piece at a time, and never uploaded.

It lists the files and those inside archives, decompresses them, shows pictures, palettes, messages and bytes, plays
sounds, and saves any of them. 3DS games have to be decrypted.

    rustup target add wasm32-unknown-unknown
    npm install
    npm run dev      # while working on it
    npm run build    # writes dist/, which any web server can serve

`wasm/` is the part in Rust. It is not in the workspace, as it needs `unsafe` to talk to JavaScript. To try it on real
games: `CARTNIP_ROMS=~/roms cargo test --release --manifest-path wasm/Cargo.toml -- --nocapture`.

The page is made with Vite, React and [shadcn/ui](https://ui.shadcn.com). The font of the titles is
[Pixelify Sans](https://github.com/eifetx/Pixelify-Sans), under the SIL Open Font License (`pixelify-sans.LICENSE`).
