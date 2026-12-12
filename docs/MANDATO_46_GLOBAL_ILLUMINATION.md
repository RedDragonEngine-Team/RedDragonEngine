# MANDATO 46 — WS02: DragonGI Advanced Radiance Transport

## 1. Stato e Architettura Attiva
- **Scalable GI SSBO (`256` probe world-space + `64` occlusori AABB + 2-bounce radiometric exchange)** attivo in produzione su Raster e Clustered Compute.
- **Ottimizzazione M46 WS08:** sulle superfici sheer-translucent (`alpha < 0.96 && !masked`, es. tende trasparenti), il fragment shader salta i loop AABB-occluded GI e specular cone sostituendoli con un campionamento rapido dell'ambiente/irradianza diffusa senza perdita visiva e con riduzione del registro/ALU pressure.
- **RTX Hybrid GI:** tracciamento Hardware Ray Query (`VK_KHR_ray_query`) per rimbalzi diffusi e speculari reali fuori schermo, combinato con probe GI per stabilità energetica.

## 2. Limitazioni Residue & Evoluzione Futura
- In modalità Raster pura la visibilità tra probe utilizza ancora 64 occlusori AABB invece di SDF/Ray-Query full-scene; l'aggiornamento asincrono GPU DDGI completo con probe relocation hardware-RT resta classificato `PARTIAL` / candidato prioritario per M47.
