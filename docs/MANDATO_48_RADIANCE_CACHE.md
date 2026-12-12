# MANDATO 48 — Shared Radiance Cache (WS14)

- Struttura: 65.536 celle DEVICE_LOCAL, hash spaziale a 4 vie, chiave (cella, ottante normale, LOD 0..4), tag a 32 bit.
- Validità: query accettata solo se il punto è nel piano della cella (`|dot(p-sp,n)| <= 0.14*cell`) e entro 0,65×cella: impedisce attraversamento di pareti sottili.
- Consumer reali: (1) 2° rimbalzo dei raggi GI (`dgi_rc_fast_peek`), (2) riflessioni diffuse/rugose e secondo hit del vetro, (3) probe update (`dgi_rc_inject`). Telemetria hit/miss corretta (`rc_telemetry` word 16..19).
- Misure (RTX 1080p): hit 330k–520k/frame, miss ~120k–150k (hit rate ~78–80%).
- A/B consumer: +5,8% (living room), +9,3% (Cornell).
- Debug view `RadianceCache` live.
- Non fatto: eviction con budget in MB configurabile da editor, uso da ReSTIR GI (WS24, M48-C). Stato: LIVE_INTEGRATED.
