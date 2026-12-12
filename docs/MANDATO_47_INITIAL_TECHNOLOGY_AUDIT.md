# M47 audit iniziale su 77d87de

Prima ricognizione statica. Indice dei riferimenti in D:\rde-m47-evidence\activation.txt. Editor e dispatch individuali da certificare.

| Sistema | Stato | Percorso e limite |
|---|---|---|
| GI | LIVE_PARTIAL | render_frame aggiorna gi.rs su bounding box e prepara UBO e overflow SSBO per clustered_lighting_pass. Nessuna prova di visibilita triangolare. |
| CascadedDdgiHierarchy | CPU_REFERENCE_ONLY | ddgi.rs senza riferimenti esterni in engine_render/src |
| VirtualShadowMapPageTable | CPU_REFERENCE_ONLY | shadow_cache.rs senza consumer esterno rilevato |
| Atlante | LIVE_PARTIAL | render_frame registra solo tile sporche ma legge anche intervalli vuoti |
| Cluster | LIVE_PARTIAL | dispatch overflow luci e probe su depth e normal. Stress 1024 richiesto separatamente |
| RTX Hybrid | LIVE_PARTIAL | showcase 20 RTX su 3060, contributi ottici da isolare |
