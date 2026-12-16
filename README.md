# Build a card

A 3D pop-up greeting card that a team signs together, for Christmas, birthdays, farewells, welcomes, congratulations, Eid or Mother's Day. It's built with Three.js, and a small Rust core compiled to WebAssembly does the link encoding, input checking and pop-up folding maths.

- Portrait or landscape cards, with paper pop-ups that unfold from the crease as the card opens; the cover bends slightly and rustles as it swings
- 20 templates across 7 occasions, including Arabic ones; 18 colour themes and 18 cover pictures
- 8 inside designs (Classic, Letter, Gold frame, Watercolour, Colour block, Signature spots, Arch, Ribbon banner), each with its own layout for the words
- 5 pop-up designs (Centrepiece and row, Pop-up words, Layered scene, Big heart, Side pieces), built from V-folds and step folds; the Rust core computes the fold geometry every frame, including off-centre folds
- Arabic and other right-to-left writing, with Cairo, Amiri, Aref Ruqaa and Reem Kufi fonts
- Typed or hand-drawn notes, a plain "All notes" list for screen readers and slow devices, and undo/redo
- A team list showing who has signed, plus a copyable reminder message
- Your logo on the cover
- An optional seal: the recipient sees a countdown until a date you choose
- Export to PDF (cover, inside, a 3D view and every message) or a short video of the card opening
- A Light mode, switched on automatically when the frame rate is low
- Words on the cover and inside that you can drag, resize, widen and restyle (font, alignment, colour)
- Handwritten notes, stickers and photos (photos stay on your device)
- A table you can decorate with 13 ready-made 3D objects: drag them in, then move, turn, resize and recolour them
- Jingle Bells, We Wish You a Merry Christmas and Happy Birthday, played live, or your own song file
- Share links that carry the whole card, with no server or sign-in, in a compact format; with Supabase, 6-character short links

## Deploy to GitHub Pages

1. Create a new repository on GitHub, for example `build-a-card`.
2. Push this folder to its `main` branch:
   ```bash
   git init && git add . && git commit -m "Build a card"
   git branch -M main
   git remote add origin https://github.com/<you>/build-a-card.git
   git push -u origin main
   ```
3. On GitHub, open **Settings → Pages** and set **Source** to **GitHub Actions**.
4. The **Build and deploy to GitHub Pages** workflow runs the Rust tests, builds `card_core.wasm` and publishes `site/`. Your card is then at `https://<you>.github.io/build-a-card/`.

## Live cards with Supabase (optional)

With a free Supabase project, the Pages version gets real-time signing and short links:

1. Create a project at supabase.com.
2. Open **SQL Editor**, paste `supabase/schema.sql`, and run it.
3. Copy **Project URL** and the **anon public** key from **Project Settings → API** into `site/config.js`, then push.
4. On your site, open **Share → Make this a live card**. You get a signing link (`#s=…`), a recipient link (`#v=…`) and a private organizer link that carries the design key (`#s=…&k=…`).

Security model: card ids are random UUIDs, so only people with a link can find a card. Notes and design changes go through database functions that check a per-note author key or the card's organizer key. Those keys sit in tables that the public API can't read, and realtime only broadcasts the tables that hold no secrets. Photos and uploaded songs stay on each device.

## How sharing works on GitHub Pages without Supabase

GitHub Pages only serves files, so there is no shared database. Instead, the card travels inside its link:

- **Pass it on to sign** (`#c=…`): whoever opens it can add their note, then use **Share** to send their updated link to the next person. Each person's browser also keeps their latest copy.
- **Send the finished card** (`#p=…`): opens read-only, ready to unwrap. **Sign it too** turns it back into an editable copy.

New links are compact: `y` + base64url(raw DEFLATE(packed JSON)). Before compressing, the page leaves out every setting that matches the occasion's defaults, uses short keys, stores colours, fonts and figure looks as palette numbers, rounds positions and packs drawings as small steps. A fresh card's link is about 50 characters after the `#p=`, and a card with ten notes about 700. Older `z` links (full JSON) still open. A cover logo is the biggest thing a link can carry, so links pack it too: a logo with see-through parts is stored as its colour (or a small JPEG of its colours) plus a 4-tone see-through map at 128 pixels, and a logo without transparency as a small JPEG. A 45,000-character line-art logo becomes about 2,700. For the shortest links with a logo, put the image in your repo next to `index.html` and paste its address under Customize → Logo on the cover: the link then carries only the address. Every incoming link is decompressed with a 1 MB limit and rebuilt field by field with length and range limits. Photos, voice messages and uploaded song files aren't put into links.

**Short links.** If the site's `config.js` has your Supabase settings, Share makes links like `https://you.github.io/build-a-card/#k7Qm2x`: the packed card is saved once in the `shares` table and the link carries only a 6-character code (57 possible characters each, so about 34 billion codes). The signing link and the finished-card link get separate codes, and the row remembers which kind it is. Anyone with a code can read that card, so treat short links like the long ones. Older `#p=@…` short links still open. If you set up Supabase before this version, run the short-links part at the end of `supabase/schema.sql` once; it upgrades the table in place, and running the whole file again is also safe. For the very shortest links, point a short custom domain at your GitHub Pages site.

The page works without WebAssembly too. If `pkg/card_core.js` is missing, for example in the claude.ai version or a plain local preview, the same formats are produced with the browser's `CompressionStream`, so links open the same either way.

## Run it locally

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.100
cargo build --manifest-path crate/Cargo.toml --release --target wasm32-unknown-unknown
wasm-bindgen crate/target/wasm32-unknown-unknown/release/card_core.wasm --target web --no-typescript --out-dir site/pkg
python3 -m http.server -d site 8080   # then open http://localhost:8080
```

`cargo test --manifest-path crate/Cargo.toml` runs the codec, input-checking and pop-up geometry tests.

## Layout

```
crate/            Rust core (wasm-bindgen): encode_share, decode_share, popup_quads
supabase/schema.sql   optional live-card database: tables, permission rules, functions
  src/lib.rs
  examples/       command-line helpers for checking links and geometry
site/index.html   the whole card: HTML, CSS and JS in one file
site/config.js    optional Supabase settings
site/pkg/         built by CI (card_core.js + card_core_bg.wasm)
.github/workflows/pages.yml
```

The same `index.html` also runs as a claude.ai artifact. There it uses the artifact's shared database for live team signing, and its Share dialog can make public links that point at your GitHub Pages copy.

## Card shapes

Five shapes: portrait, landscape, square, tall and slim, and wide. Portrait, square and slim open like a book. Landscape and wide fold like a tent. Every template, inside design and pop-up adapts to the shape you pick, and text layouts are saved per shape.

## Pop-up designs

11 pop-up designs: centrepiece and row, pop-up words, layered scene, big heart, side pieces, rainbow arch, starburst, window frame, bunting, stage rows and twin hearts. Each one takes its colours and pictures from the card's occasion and theme.

## Scenery

Under Customize, Scenery around the card has 12 ready-made setups (cosy corner, party table, winter wonderland, pile of presents, garden party, lantern night, simple and clean, winners podium, bon voyage, candlelight, sweet treats, empty table) and a Shuffle button that builds a random one. Shuffle is also in decorate mode. Table and backdrop sets the surface: theme colours, oak, walnut, marble, snow, grass, beach sand, velvet or night sky.

## Cardboard figures, the build, and more

- **Cardboard figures.** Everyone who signs gets a flat cardboard figure with their name on its stand. In the note window, pick hair, hair colour, skin, outfit and an extra (party hat, glasses, bow tie, crown, headphones, scarf, elf or Santa hat). A new signer's figure walks to the card, posts the note and finds a spot. Tap a figure to make it jump and see its note. Figures cheer when the card opens. Turn them off under Customize.
- **The build.** The first time the card opens, a cardboard crew carries each decoration in and sets it down. Customize can turn this off or play it again.
- **Cardboard kit.** Decorate mode has walls, arches, a stage, stairs, a podium, signs with your own words, a house, a fence, a paper tree, a toy plane, a market stall and cardboard people with poses. Kit pieces snap to a half-step grid.
- **Story setups.** Airport farewell, Birthday stage, Victory parade, Night market and Santa's workshop, in the scenery list.
- **Candles.** Blow out the candles button. On GitHub Pages it listens to the microphone for a puff; elsewhere the button blows them out.
- **Group photo.** Share, then Group photo: a PNG of the open card with everyone's figures and a caption with all the names.
- **Envelope.** Recipients (preview links, live view links, or viewers who can't edit) first see the card sealed in an envelope. Customize can turn this off or preview it. You can also set the words on the envelope (they default to "For" and the recipient's name), add a small line under them, and put your cover logo on the wax seal or on the envelope itself. A postage stamp goes on the envelope too: the card's cover picture, a heart, star, flower, plane, your logo, or two stamps, with an optional postmark showing the date and occasion.
- **Voice.** On this site you can record a voice message (up to 20 seconds) with a note; tap the person's figure to play it. Voice messages are kept on this device and in live cards, not in share links, which would get too long. Figures can also read notes aloud using the browser's voice.
- **AR.** On phones that support WebXR augmented reality (Chrome on many Android phones), a See it on your desk button places the card on a real table through the camera.

If you set up Supabase before this version, run this once in the SQL editor so voice messages fit:

    alter table public.notes drop constraint notes_data_size, add constraint notes_data_size check (pg_column_size(data) < 200000);
