"""Derive technical appendices from recorded results. Requires completed pi_* runs."""
from pathlib import Path
import json
import numpy as np
from energy import root

def load(name):
    return json.loads((root/name).read_text(encoding="utf-8-sig"))

def doc(name, title, intro, headings, rows, end):
    lines = ["# M48 · "+title,"",intro,"","| "+" | ".join(headings.split("/"))+" |",
             "|"+"---|"*len(headings.split("/"))]
    for row in rows:
        assert len(row)==len(headings.split("/"))
        lines.append("| "+" | ".join(f"{x:.3f}" if isinstance(x,float) else str(x) if x is not None else "n.d." for x in row)+" |")
    lines.extend(["",end,"","Fonte locale in D:/rde-m48-evidence. Build renderer 9dee405, RTX 3060.",""])
    Path(f"docs/MANDATO_48_{name}.md").write_text("\n".join(lines),encoding="utf8")

def scene(name):
    m=load(name+"/run.json")
    assert m["sha256"]==load("pi_after/run.json")["sha256"]
    return load(name+"/results.json")["scenes"][0]

data=load("pi_metrics.json")
rows=[]
for name,values in data.items():
    c=load(f"pi_after/reference/{name}/comparison.json")["comparison_realtime_vs_path_tracer"]["final"]
    v=values["final_after"]
    rows.append([name,values["final_base"]["bias"],v["bias"],*v["bias_rgb"],v["rmse"],c["mape_pct"],c["chroma_error"],c["ssim_windowed"]])
doc("HDR_METRICS","Errori del composito HDR",
    "Il riferimento comune è il PT aggiornato a 1.024 SPP. Le colonne di bias sono percentuali. RMSE è calcolato sulle triple RGB lineari, SSIM sulla luminanza mappata per il display.",
    "Scena/Prima/Dopo/R/G/B/RMSE/MAPE %/Croma/SSIM",rows,
    "Solo il piano rientra nel 10% complessivo. La finestra peggiora lievemente. Gli errori medi nascondono distribuzioni spaziali molto diverse. Per le code P50, P95 e P99 consultare pi_metrics.json, per la griglia 3 × 3 i comparison.json di pi_after.")

doc("PT_CONVERGENCE","Stabilità del riferimento",
    "Le due stime usano semi diversi. La variazione è la media a 1.024 SPP meno la media a 4.096 SPP, divisa per la seconda. RMSE relativo usa la luminanza media a 4.096 SPP. Il confronto RTX conserva lo stesso frame.",
    "Scena/Delta PT %/RMSE relativo/Bias RTX %/Diretta %/Indiretta %",
    [[name,v["final"]["delta_pt_pct"],v["final"]["pt_relative_rmse"],*[v[x]["rt_bias_pct"] for x in ("final","direct","indirect")]] for name,v in sorted(load("pi_extended.json").items())],
    "Le medie variano meno dell’1%. La struttura locale dello sweep metallico resta rumorosa. Il piano non ha richiesto la seconda campagna. Le stime non sono intervalli di confidenza. Dati in pi_extended.json e pi_extended/reference.")

modes=["raster","rtx","living_di"]
runs={f"pi_{mode}_{i}":scene(f"pi_{mode}_{i}") for mode in modes for i in range(3)}
rows=[]
for key,s in runs.items():
    ms=np.asarray(s["wall_samples_ms"][64:])
    rows.append([key,len(ms),1000/ms.mean(),*np.percentile(ms,[50,95,99]),1000/np.sort(ms)[-int(np.ceil(len(ms)*.01)):].mean(),s["gpu_frame_p50_ms"]])
doc("LIVING_ROOM","Living Room a 1080p",
    "Tre processi indipendenti per percorso, High nativo. Per ogni prova si scartano altri 64 campioni dei 256 salvati. FPS da tempo medio, 1% low dal tempo medio dei due frame più lenti. Percentili wall-clock in ms. La mediana GPU include i 256 campioni.",
    "Prova/N/FPS/P50/P95/P99/1% low/GPU P50",rows,
    "Il raster conserva 1.638 draw call. RTX standard scarta sette luci aggiuntive, living_di le carica tutte tramite ReSTIR. Nessuno dei due percorsi RTX raggiunge 60 FPS. Non è stato impiegato frame generation. Origine nei results.json delle prove indicate.")

rows=[]
for key,s in runs.items():
    w=np.array(s["waits_acquire_fence_present_ms"])[64:]
    rows.append([key,*np.median(w,axis=0),*np.percentile(w[:,2],[95,99]),s["frame_signature"]["draw_calls"]])
doc("FRAME_PACING","Attese e registrazione dei comandi",
    "Mediane in millisecondi delle attese sull’acquisizione, sulla fence e sulla presentazione. Gli ultimi due percentili riguardano solo la presentazione. Stesso campione di 192 frame delle misure Living Room.",
    "Prova/Acquire/Fence/Present/Present P95/Present P99/Draw",rows,
    "Nel raster la presentazione assorbe la quota maggiore dell’attesa osservata. Il tempo può sovrapporsi all’esecuzione GPU, quindi non va sommato al tempo GPU. In RTX prevale il costo dei raggi. I contatori a zero del percorso compute non dimostrano assenza di lavoro. Mancano la registrazione CPU isolata e una prova multi-draw indirect.")

scale=load("pi_scale.json")
doc("NATIVE_RESOLUTIONS","Risoluzioni native",
    "Living Room a 1440p e 4K. Una prova esplorativa di 128 frame per configurazione. Il JSON pi_scale.json conserva anche i percentili wall-clock. La risoluzione interna è quella restituita dal renderer.",
    "Prova/Interna/FPS/GPU P50 ms/GPU P95 ms/GPU P99 ms",
    [[k," × ".join(map(str,v["internal_resolution"])),v["wall_fps"],v["gpu_frame_p50_ms"],v["gpu_frame_p95_ms"],v["gpu_frame_p99_ms"]] for k,v in scale.items() if k.startswith(("pi_raster","pi_rtx"))],
    "Il raster 4K supera 27 ms. Il profilo RTX è quello standard con coda non caricata. Non sono stati verificati equivalenza con XeSS, ripetibilità a queste risoluzioni e tempi separati delle trasparenze.")

rows=[]
for k,v in scale.items():
    if not k.startswith(("pi_uniform","pi_concentrated")): continue
    t=v["restir_di_telemetry"]
    rows.append([k,t["tail_lights_uploaded"],t["grid_max_lights_per_cell"],v["wall_fps"],v["gpu_frame_p50_ms"],t["gpu_ms"],scene(k)["rtx_last_frame"]["profiler"]["cpu_prepare_ms"]])
doc("LIGHT_SCALING","Carico di luci locali",
    "Scena 19 a 1280 × 720, GI High e ReSTIR DI. Il primo gruppo contiene 64 luci. Le colonne DI e preparazione CPU sono istantanee del frame riportato, non mediane.",
    "Prova/Coda caricata/Picco per cella/FPS/GPU P50 ms/DI ms/CPU ms",rows,
    "Le scansioni quadratiche del rilevamento luci in DragonGI sono state sostituite da indici hash. Nello storico M48-C uniforme a 16.384 luci risultavano 4,58 FPS su 60 campioni. La prova attuale ha 128 campioni e include altre modifiche. Non isola il guadagno del solo indice. Resta da verificare la copertura fotometrica. 8.192 luci non certificate e 16.384 sperimentali.")

sample=["pi_raster_0","pi_rtx_0","pi_living_di_0","pi_uniform_8192","pi_concentrated_16384"]
rows=[]
for key in sample:
    f=scene(key)["frame_signature"]
    rows.append([key,", ".join(f["executed_passes"]),len(f["resources_written"]),len(f["resources_consumed"]),str(f["unused_produced_resources"])])
doc("RENDERGRAPH","Pass e risorse dichiarati",
    "La tabella legge frame_signature dai results.json. I conteggi descrivono le voci registrate dalla firma, non le singole transizioni Vulkan.",
    "Prova/Pass/Scritture/Letture/Prodotti senza consumo",rows,
    "Il confronto fra pi_rtx_0 e pi_living_di_0 mostra il limite della firma. Per stabilire se ReSTIR ha lavorato servono anche pixels_shaded e tail_lights_uploaded. Una lista vuota di risorse inutilizzate non dimostra l’assenza di allocazioni superflue.")

rows=[]
for key in ["pi_rtx_0","pi_living_di_0","pi_rtx_2560","pi_rtx_3840","pi_uniform_16384"]:
    s=scene(key)
    p=s["rtx_last_frame"]["profiler"]
    rows.append([key,s["tracked_local_bytes"]/2**20,*[p[x]/2**20 for x in ("render_target_vram_bytes","texture_vram_bytes","mesh_tri_arena_bytes","tlas_bytes","scratch_pool_bytes")]])
doc("VRAM","Memoria tracciata",
    "Valori in MiB dal profiler RTX. Il primo contatore e le voci delle singole risorse hanno perimetri diversi. Non sommarli.",
    "Prova/Locale tracciata/Target/Texture/Arena triangoli/TLAS/Scratch",rows,
    "L’aumento dei target con la risoluzione va distinto dalla memoria della geometria riutilizzata. La telemetria di allocazione non misura la residenza fisica, la pressione del driver o le espulsioni.")

rows=[]
for key in ["pi_rtx_0","pi_living_di_0","pi_uniform_8192","pi_uniform_16384"]:
    g=scene(key)["dragon_gi_telemetry"]
    rows.append([key,*[g[x] for x in ("total_resident_probes","active_probes","relocated_probes","inside_geometry_probes","probe_budget_this_frame","scheduled_probes_this_frame","radiance_cache_hits","radiance_cache_misses")]])
doc("PROBE_TELEMETRY","Sonde e cache nel frame",
    "Snapshot del blocco dragon_gi_telemetry. Le sonde ricollocate possono essere classificate separatamente da quelle attive. Il budget non equivale al numero di sonde convergenti.",
    "Prova/Residenti/Attive/Ricollocate/Interne/Budget/Pianificate/Cache hit/Cache miss",rows,
    "I contatori dimostrano attività nelle scene campionate. Mancano serie per singola sonda ai frame 1, 16, 64, 256 e 1.024 e misure dei confini fra clipmap.")

sig=load("pi_signals.json")
doc("DENOISER_METRICS","Segnale prima e dopo il filtro",
    "Misura istantanea a 320 × 180 dopo 256 frame. L’ultima colonna confronta l’immagine filtrata con la prima esecuzione standard della stessa scena. Il prefisso m47_prod deriva dal nome storico dei file.",
    "Prova/Grezzo/Filtrato/Delta %/RMSE rispetto allo standard",
    [[k.replace("_m47_prod",""),v["raw_luma"],v["filtered_luma"],v["delta_pct"],v["rmse_vs_normal"]] for k,v in sig.items() if "raw_luma" in v],
    "Il secondo processo non riproduce bit per bit il primo. La differenza negativa osservata nelle due stanze richiede medie temporali e verifica del clamping prima di escludere una perdita sistematica. Fonte pi_signals.json.")

doc("TEMPORAL_SEQUENCE","Laboratorio ottico in movimento",
    "600 frame RGBA a 320 × 180. La metrica misura il valore assoluto medio della differenza RGB tra frame consecutivi, in livelli su 255. Per ciascun tratto si esclude il salto iniziale.",
    "Primo frame/Condizione/P50/P95/Massimo",
    [[k,label,*sig["display_frame_mad_p50_p95_max"][k]] for k,label in zip(["0","60","240","360","480","540"],["Statica","Traslazione","Oscillazione e comando solare","Cambio FOV","Esposizione dimezzata","Ripristino"])],
    "L’intervallo statico finale torna vicino a quello iniziale. Il MAD non distingue una scia dal movimento reale e non misura il salto al cambio di camera. Restano da validare porte e personaggi animati. Dati in pi_signal_motion/frame_sequences.")
