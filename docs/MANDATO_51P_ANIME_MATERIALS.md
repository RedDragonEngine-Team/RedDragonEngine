# MANDATO 51-P — Anime Materials & Textures Report

## Materiale authorato (`Saved/materials/palermo_anime_salvo_ironclad.mat.json`)
- **Shading model:** `StylizedAnime` (coerente con i materiali anime di Palermo, editabile dal Material Inspector di Dragon Editor).
- **Texture PBR preservate a risoluzione nativa:**
  - `albedo_texture`: `Content/Textures/SalvoMeshy/salvo_basecolor.png` (4096×4096)
  - `normal_texture`: `Content/Textures/SalvoMeshy/salvo_normal.png` (4096×4096, `normal_scale: 0.85`)
  - `metallic_roughness_texture`: `Content/Textures/SalvoMeshy/salvo_mr.png` (2048×2048)
- **Calibrazione anti-plastica:** `roughness: 1.0`, `metallic: 1.0` (per delegare la separazione pelle/stoffa/borchie metalliche alla mappa MR reale), `specular_factor: 0.55`, `sheen_color: [0.08, 0.07, 0.10]`, `double_sided: true`.

## Verifica multi-illuminazione (Vulkan reale)
- **Giorno (`Anime Daylight` — `01_front.png`, `08_piazza.png`):** pelle calda leggibile, giacca nera con pieghe e cerniere ben distinte, capelli castani senza glare artificiale.
- **Notte (`Anime Night` — `09_night.png`) & Neon (`Anime Urban Neon` — `10_neon.png`):** silhouette e dettagli metallici (borchie, fibbia, lacci anfibi) rimangono chiaramente leggibili anche in ombra profonda.
- **Concerto (`Anime Concert` — `10b_concert.png`):** eccellente risposta alle luci viola/magenta e ai lampioni dorati di Piazza Noce.
- **Dialogo (`Anime Dialogue` — `14_new_portrait_512.png`):** volto nitido e naturale in primo piano.
