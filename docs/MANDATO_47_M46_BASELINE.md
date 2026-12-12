# Baseline M46

Eseguibile release preesistente in D:\rde-m42-target, prima delle modifiche, RTX 3060, 1920×1080, 12 frame di riscaldamento e 60 campioni. Il worktree era a 77d87de. Il JSON storico riporta cd0dcb7 come base fissa. Il binario non è stato ricostruito per dimostrarne la provenienza bit per bit.

| Scena | GPU P50 ms | GPU P99 ms |
|---|---:|---:|
| 01 soggiorno | 10,287 | 10,838 |
| 02 casa | 10,184 | 10,835 |
| 03 operatore | 4,889 | 5,317 |
| 17 ombre | 4,797 | 5,082 |
| 19 griglia con 256 richieste | 4,557 | 4,828 |
| 19 con 1.024 richieste e 994 attive | 9,463 | 9,936 |
| 20 vetro raster | 5,313 | 5,616 |
| 20 vetro RTX | 15,093 | 15,407 |

Dati in baseline, stress46 e rt46. Nella 01 il valore 0,000016 ms è un intervallo tra timestamp con atlante già valido. I risultati M47 escludono gli intervalli senza lavoro. Le metriche wall misurano la chiamata render_frame, inclusi wait e present. I campioni non bastano a stimare uno 0,1% low robusto.
