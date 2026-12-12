# Grafo ed esecuzione · WS39–44

Il frame Vulkan registra ClusteredLighting e clustered_hdr separatamente dal precedente nome del pass VFX. SunShadowPageUpdate identifica le scritture di pagine. RayQueryProbeUpdate precede ProductionRayQuery e le risorse prodotte e consumate includono probe_radiance_moments. La dipendenza reale è una barriera compute tra i due dispatch. Le firme antecedenti a 5fac156 possono usare il nome VFX anche per il compute clustered.

La firma descrive l’esecuzione. Il compilatore di render_graph.rs non governa ancora tutte le allocazioni e le barriere Vulkan. La lettura delle statistiche tile è sincrona dopo la finestra di misura. La VRAM riportata è la memoria tracciata dal renderer, non la residenza completa del processo.
