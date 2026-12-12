# Volumetria · WS32–33

shaders.rs calcola profondità ottica e trasmittanza della nebbia con i contributi di atmosphere_fog.wgsl. L’attenuazione per visibilità è presente anche nella scrittura del G-buffer. In RTX la densità è subordinata al flag della nebbia e alla modalità Lit.

Il test urbano non separa il costo della nebbia. Non sono stati verificati una griglia volumetrica temporale, ombre delle nuvole o un profilo atmosferico dinamico. Occorre isolare il segnale prima della ricostruzione temporale.
