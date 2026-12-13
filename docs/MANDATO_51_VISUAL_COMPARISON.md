# MANDATO 51 — Visual Comparison vs Reference Images

Valutazione onesta delle 6 immagini di riferimento (`D:\rde-m51-evidence\references-preview.jpg`, `ref4.jpg`, `ref5.jpg`) rispetto agli screenshot reali catturati dal renderer Vulkan di `MetallariVsTruzzi`.

| Area (WS67) | Classificazione | Evidenze & Differenze residue |
| --- | --- | --- |
| **Silhouette protagonista** | PARZIALMENTE CONFORME | `Remy.glb` è correttamente posato a terra (`01_salvo_front.png`), ma non ha ancora la chioma lunga fluente e la giacca di pelle borchiata del design anime custom delle reference |
| **Materiali & Pelle** | BUONA APPROSSIMAZIONE | Glare capelli e pelle ricalibrati (`hero51-face.png`, `03_salvo_face.png`); preservati i materiali authorati in standalone |
| **Capelli** | PARZIALMENTE CONFORME | Ridotto l'effetto plastica; mancano ciocche scolpite anime e fisica secondaria |
| **Abbigliamento & Accessori** | PARZIALMENTE CONFORME | T-shirt metal leggibile, ma manca giacca in pelle nera con borchie/catene |
| **Illuminazione & Preset** | BUONA APPROSSIMAZIONE | Gli 11 preset Anime (`11_piazza_sunset.png`, `13_piazza_neon.png`, `preset_concert.png`) riproducono efficacemente il contrasto oro/viola-magenta di Palermo notturna/concerto |
| **Colori & Color Grading** | BUONA APPROSSIMAZIONE | Neri leggibili, buon contrasto caldo/freddo nei preset notte/neon/concerto |
| **Ombre & Contatto** | BUONA APPROSSIMAZIONE | Risolto l'affondamento caviglie in Piazza Noce; ombre nette sotto personaggi e monumento (`01_salvo_front.png`, `10_piazza_day.png`) |
| **Texture ambientali Palermo** | BUONA APPROSSIMAZIONE | Eliminato l'effetto specchio azzurro sull'asfalto asciutto (`10_piazza_day.png`); monumenti, basolato e facciate di Piazza Noce coerenti |
| **HUD & DragonUI** | CONFORME AL TARGET DELLA VERTICAL SLICE | Ritratto anime, barra HP inclinata, 5 segmenti energia, 4 slot skill, minimappa perfettamente circolare con GIS, nameplate separate e zero deformazioni su 8 aspect ratio (`m51-hud.png`, `m51-pie.png`) |
| **VFX & Abilità (Heavy Punch / Scream)** | PARZIALMENTE CONFORME | Banner abilità, hitstop, FOV/slow-mo e emitter Niagara attivi; mancano mesh VFX dedicate (teschio gigante 3D e pentagrammi/note della 6ª reference) |
| **Animazioni & Chitarra** | PARZIALMENTE CONFORME | Clip salto e fendente FBX retargettate su 52 tracce (`clips51.mp4`); `Protagonist_ElectricGuitar` ancora presente come pickup indipendente in scena e da integrare con IK a due mani |
| **Identità artistica complessiva** | BUONA APPROSSIMAZIONE | Forte miglioramento rispetto a M50, soprattutto con `Anime Urban Neon` e `Anime Concert` su Piazza Noce |
