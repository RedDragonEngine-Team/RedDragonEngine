# Ombre e timing · WS02 e WS12

render_frame registra i timestamp +3 e +4 attorno all’atlante anche quando il ramo di disegno è vuoto. Il fattore è timestampPeriod in nanosecondi diviso 1.000.000. Il difetto osservato era l’inclusione degli intervalli vuoti nella media.

Lo stato è associato allo slot della submission. Il benchmark conserva EXECUTED, CACHED, NOT_APPLICABLE, SKIPPED e INVALID_MEASUREMENT. Solo EXECUTED con delta positivo alimenta la media. In atlas la scena 13 ha 60 esecuzioni da 0,068692 ms medi e la 17 ha 60 riusi con tempo nullo JSON. La telemetria storica del profiler generico conserva gli intervalli grezzi. La distinzione semantica completa resta da estendere agli altri pass.
