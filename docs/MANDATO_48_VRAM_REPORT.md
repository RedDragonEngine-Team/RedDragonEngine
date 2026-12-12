# M48 Â· Memoria tracciata

Valori in MiB dal profiler RTX. Il primo contatore e le voci delle singole risorse hanno perimetri diversi. Non sommarli.

| Prova | Locale tracciata | Target | Texture | Arena triangoli | TLAS | Scratch |
|---|---|---|---|---|---|---|
| pi_rtx_0 | 776.556 | 276.855 | 866.425 | 297.842 | 0.473 | 1.691 |
| pi_living_di_0 | 776.556 | 276.855 | 866.425 | 297.842 | 0.473 | 1.691 |
| pi_rtx_2560 | 991.888 | 492.188 | 866.425 | 297.842 | 0.473 | 1.691 |
| pi_rtx_3840 | 1607.122 | 1107.422 | 866.425 | 297.842 | 0.473 | 1.691 |
| pi_uniform_16384 | 131.185 | 123.047 | 0.000 | 0.216 | 0.023 | 0.016 |

Lâ€™aumento dei target con la risoluzione va distinto dalla memoria della geometria riutilizzata. La telemetria di allocazione non misura la residenza fisica, la pressione del driver o le espulsioni.

Fonte locale in D:/rde-m48-evidence. Build renderer 9dee405, RTX 3060.

