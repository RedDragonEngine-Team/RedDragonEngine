# Emissione · WS11

Nella scena 21 i materiali m47_window, m47_blue, m47_pink e m47_lamp hanno emissione lineare esplicita. Le luci di facciata e i fari mobili sono sorgenti separate. La visibilità di un’insegna non dimostra l’efficacia del trasporto indiretto.

Il ramo RTX accumula mat_s.emissive sul primo impatto secondario e mat2.emissive sul rimbalzo successivo. Il raster valuta anche candidati emissivi in render_frame.rs. Servono un confronto a sole superfici emissive e un campionatore per area con verifica della conservazione del flusso.
