# ReSTIR · WS10 aperto

clustered_lighting.rs contiene un reservoir DI, un tipo per campioni GI e CLUSTERED_RESTIR_WGSL. La compilazione di clustered_restir_main è coperta da un test. Nel percorso Vulkan misurato non è stata dimostrata una catena di reservoir DI/GI temporali con output consumato.

La selezione dei primi 128 bit per tile è deterministica a parità di ordine CPU. Non costituisce un campionatore ReSTIR. Restano da integrare pdf, pesi, ricampionamento, visibilità e invalidazione su disocclusioni.
